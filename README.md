<div align="center">

![pigou — Congestion Tolls & Live Token Base-Fees](./assets/banner.jpg)

# pigou

**Pigouvian congestion tolls, EIP-1559 multi-resource token base-fees, and Naor (1969) queue admission control for multi-agent fleets.**

[![Crates.io](https://img.shields.io/crates/v/pigou.svg?style=flat-square&logo=rust)](https://crates.io/crates/pigou)
[![PyPI](https://img.shields.io/pypi/v/pigou.svg?style=flat-square&logo=python&logoColor=white)](https://pypi.org/project/pigou/)
[![Python 3.9+](https://img.shields.io/badge/python-3.9%2B%20(abi3)-3776AB?style=flat-square&logo=python&logoColor=white)](https://pypi.org/project/pigou/)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-10B981?style=flat-square&logo=rust)](./crates/pigou/src/lib.rs)
[![License: MIT](https://img.shields.io/badge/license-MIT-F59E0B?style=flat-square)](./LICENSE)

</div>

---

`pigou` charges each request a toll equal to its demand on each shared resource times that resource's current price, admits the requests whose value covers the toll in order of tip per unit of capacity used, and then raises or lowers each price by how far admitted usage landed from the target load.

## Run It

From a fresh clone, with a stable Rust toolchain:

```sh
git clone https://github.com/david-engelmann/pigou
cd pigou
cargo run -q -p pigou --example quickstart
```

Output:

```text
Admitted: ["interactive_fix"] | Next shadow price: 0.036351
Naor threshold: n*=13 (vs selfish=80), toll*=9.975
Kelly TPM shares: [10000.0, 30000.0, 60000.0]
```

The example is [`crates/pigou/examples/quickstart.rs`](./crates/pigou/examples/quickstart.rs). It clears one epoch with two requests over token and KV-cache capacity, where the low-value retry does not cover its toll and is turned away. It then computes the queue admission cutoff and entry toll for one M/M/1 server, and splits 100,000 tokens per minute across three weighted streams.

## Scope

| In scope | Entry point |
| :--- | :--- |
| Per-resource prices that move multiplicatively toward a target utilization, bounded by a minimum and maximum price | `ResourceDimension::new`, `CongestionController::observe_epoch` |
| Clearing one epoch of multi-resource requests, shedding those whose value is below the toll and packing the rest within hard capacity | `CongestionController::clear_epoch` |
| Pricing a single request against current prices without changing state | `CongestionController::evaluate_request` |
| One per-token price for a context compiler, combining a base price with weighted resource prices | `CongestionController::kantor_shadow_price` |
| Welfare-maximizing admission cutoff and entry toll for an M/M/1 queue | `naor_toll` |
| Proportional-fair rate split under a capacity with optional per-stream bounds | `kelly_allocate` |
| Python bindings for the same API | `crates/pigou-py` |

| Out of scope | Notes |
| :--- | :--- |
| Measuring usage, enforcing quotas or retrying requests | You report usage and requests, and act on the decisions it returns |
| Collecting payments | Tolls and tips are computed amounts only |
| Queue models other than M/M/1 | `naor_toll` assumes Poisson arrivals and exponential service |
| Networking and persistence | Pure library with `serde` and `thiserror` as its only dependencies, plus byte snapshots via `to_bytes` and `from_bytes` |

## Related Repos

- [`vickrey`](https://github.com/david-engelmann/vickrey) runs procurement auctions and audit escrows for contracted work.
- [`harsanyi`](https://github.com/david-engelmann/harsanyi) assigns credit to agents in a pipeline and prunes the ones that cost more than they add.
- [`chow`](https://github.com/david-engelmann/chow) routes work through inspection tiers and spot audits.
- [`deror`](https://github.com/david-engelmann/deror) allocates shared resources without money.

## Docs

- [docs/README.md](./docs/README.md) is the docs index.
- [docs/api.md](./docs/api.md) covers each public function, its inputs and its result fields.
- [CHANGELOG.md](./CHANGELOG.md) lists changes by release.
- [CONTRIBUTING.md](./CONTRIBUTING.md) lists the local checks.
- [SECURITY.md](./SECURITY.md) covers reporting a vulnerability.

---

## Why `pigou` Exists

During traffic spikes or recursive subagent fan-out storms, shared TPM quotas, GPU KV-cache blocks, and tool concurrency slots saturate simultaneously. Unpriced FIFO gateways trigger **HTTP 429 retry storms** that burn preflight overhead on doomed retries, while static per-agent quotas (`C / N`) strand idle capacity whenever only a subset of agents burst.

Named after **Arthur Cecil Pigou** (1920), `pigou` prices multi-dimensional congestion in real time via multiplicative **EIP-1559 / Kelly (1998) shadow prices**, sheds low-value speculative spam before execution, solves **Pinhas Naor's (1969) exact M/M/1 queue admission toll**, and emits live per-token shadow prices `$\lambda_t$` directly into `kantor`.

![pigou congestion storm money shot](./assets/money-shot.svg)

---

## Live Terminal Session

![pigou live terminal session](./assets/demo.svg)

---

## Quickstart

```python
import pigou

dims = [
    pigou.ResourceDimension("input_tpm", capacity=168_000.0, target_utilization=0.75, initial_price=0.00025),
    pigou.ResourceDimension("kv_blocks", capacity=672.0, target_utilization=0.75, initial_price=0.03),
]
ctrl = pigou.CongestionController(dims, base_token_price=0.00005)

res = ctrl.clear_epoch([
    pigou.AdmissionRequest("urgent_fix", value=48.0, demands={"input_tpm": 7_000.0, "kv_blocks": 24.0}, priority_tip=6.0),
    pigou.AdmissionRequest("spec_retry", value=0.9, demands={"input_tpm": 8_000.0, "kv_blocks": 28.0}),
])
lambda_t = ctrl.kantor_shadow_price({"input_tpm": 1.0, "kv_blocks": 1.0 / 256.0})
```

---

## Mathematical Specification

1. **Multiplicative EIP-1559 / Kelly Shadow-Price Dynamics:**
   $$\lambda_{r, t+1} = \operatorname{clamp}\!\left(\lambda_{r, t} \exp\!\left(\eta_r \frac{u_{r,t} - \rho_r^* C_r}{\rho_r^* C_r}\right),\; \lambda_{r,\min},\; \lambda_{r,\max}\right)$$
   Updated strictly from *admitted* usage $u_{r, t} \le C_r$ (Roughgarden 2021 sybil-resistance: spoofed rejected bids cannot manipulate base fees).
2. **Pinhas Naor (1969) Exact M/M/1 Queue Regulation (`naor_toll`):**
   Maximizes steady-state social welfare $W(n) = R \Lambda (1 - P_n) - c_w L(n)$ over integer cutoffs $n \le n_{\text{self}} = \lfloor R\mu / c_w \rfloor$ via discrete-concave binary search with overflow-free state-reversal symmetry ($r = 1/\rho$ for $\rho > 1$).
3. **Kelly Proportional-Fairness Water-Filling (`kelly_allocate`):**
   Solves $\max_x \sum_i w_i \ln x_i$ subject to $\sum_i x_i \le C$ and $x_i \in [\underline{x}_i, \overline{x}_i]$.

---

## Benchmark: 300-Epoch 24-Agent Congestion Storm

Reproduce locally with `./.venv/bin/python benchmarks/bench_congestion_storm.py`:

```text
pigou 24-Agent Congestion Storm Benchmark (300 epochs, 2 fan-out storms)
------------------------------------------------------------------------------------
Controller                 Realized Welfare   Urgent Admitted     429 Storms
------------------------------------------------------------------------------------
pigou (EIP-1559 + tips)             65220.1           100.00%              0
Unpriced FIFO + Retries             48818.3           100.00%          11295
Static Per-Agent Quota              16016.6            11.62%              0
------------------------------------------------------------------------------------
```

<!-- bench-provenance:start -->
> **Library time:** median **60.25 ms** (IQR 40.56–170.80 ms) over 5 runs · wall time 163.58 ms · Apple M3 Max · rustc 1.99.1 (58cf8f9c3 2026-10-13) (Homebrew) · Python 3.12.7 · outcome lines verified identical across all runs · [raw results](./benchmarks/results/latest.json)
<!-- bench-provenance:end -->

---

## The Agent Economics Suite

| Library | Mechanism | Production Problem Solved |
| :--- | :--- | :--- |
| [**`chow`**](https://github.com/david-engelmann/chow) | Costly State Verification & Bellman Cascades | Routes noisy inspection tiers & Stackelberg spot audits (`-75.0%` cost vs. static cutoff). |
| [**`wald`**](https://github.com/david-engelmann/wald) | Anytime-Valid Betting E-Processes & A/B | Sequential evals, drift detectors & `e-BH` FDR (`-63.6%` samples, valid $\alpha \le 5\%$). |
| [**`brierbook`**](https://github.com/david-engelmann/brierbook) | Cholesky Correlation LMSR & Truth Serum | Discounts correlated LLM judge clones + small-$N$ RBTS (`82.2%` vs. `63.0%` majority vote). |
| [**`kantor`**](https://github.com/david-engelmann/kantor) | Picard Min-Cut & Shadow-Price Context Compiler | Exact DAG ancestor closures with KV-cache & spam pricing (`100.3%` util @ `19.0%` cost). |
| [**`deror`**](https://github.com/david-engelmann/deror) | Karma Clearinghouse, Bundles & Cycle Netting | Non-monetary Gale-Shapley / Walrasian locks & deadlock swaps (`1.0 ep` p99, `0` lockouts). |
| **`pigou`** *(this repo)* | EIP-1559 Congestion Tolls & Naor Admission | Multi-resource token base-fees & queue tolls (`0` HTTP 429 storms, live `kantor` $\lambda_t$). |
| [**`weitzman`**](https://github.com/david-engelmann/weitzman) | Pandora's Box Optimal Sequential Search | Exact reservation-price Best-of-$N$ & DAG probing (`>55%` compute saved vs. fixed Best-of-$N$). |
| [**`harsanyi`**](https://github.com/david-engelmann/harsanyi) | Counterfactual DAG Shapley & Agent Pruning | Order-ideal Harsanyi attribution, synergy matrices & deadweight subagent pruning. |
| [**`vickrey`**](https://github.com/david-engelmann/vickrey) | Second-Score Auctions, VCG & Escrows | Multi-attribute subagent procurement & Holmström–Laffont anti-shirking bonds. |
| [**`kamenica`**](https://github.com/david-engelmann/kamenica) | Rational Inattention & Persuasion Auditing | Blahut–Arimoto telemetry compression & selective-disclosure sycophancy detection. |
| [**`walras`**](https://github.com/david-engelmann/walras) | Fisher DRF & Arrow–Debreu General Equilibrium | Multi-resource Eisenberg–Gale / Leontief DRF shadow prices & 11-crate full-stack clearing. |

---

## License

MIT License — Copyright (c) 2026 David Engelmann. See [LICENSE](./LICENSE).
