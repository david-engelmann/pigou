<div align="center">

![pigou, congestion tolls and live token base fees](./assets/banner.jpg)

# pigou

**Pigouvian congestion tolls, EIP-1559 multi-resource token base-fees, and Naor (1969) queue admission control for multi-agent fleets.**

[![CI](https://github.com/david-engelmann/pigou/actions/workflows/ci.yml/badge.svg)](https://github.com/david-engelmann/pigou/actions/workflows/ci.yml)
[![Python 3.9+](https://img.shields.io/badge/python-3.9%2B%20(abi3)-3776AB?style=flat-square&logo=python&logoColor=white)](./crates/pigou-py/pyproject.toml)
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
| Checking that a price loop settles, given the demand elasticity at its target | `classify_step_size`, `max_stable_step_size`, `CongestionController::stability_report` |
| Capping one tenant's spend per epoch across its requests | `AdmissionRequest::with_tenant`, `CongestionController::set_tenant_budget` |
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
- [docs/how-it-works.md](./docs/how-it-works.md) works the quickstart tolls and a queue-admission toll by hand.
- [examples/README.md](./examples/README.md) lists the examples and what each one shows.
- [CHANGELOG.md](./CHANGELOG.md) lists changes by release.
- [CONTRIBUTING.md](./CONTRIBUTING.md) lists the local checks.
- [SECURITY.md](./SECURITY.md) covers reporting a vulnerability.

---

## Why `pigou` Exists

During traffic spikes or recursive subagent fan-out storms, shared TPM quotas, GPU KV-cache blocks, and tool concurrency slots saturate simultaneously. Unpriced FIFO gateways trigger **HTTP 429 retry storms** that burn preflight overhead on doomed retries, while static per-agent quotas (`C / N`) strand idle capacity whenever only a subset of agents burst.

Named after **Arthur Cecil Pigou** (1920), `pigou` prices multi-dimensional congestion in real time via multiplicative **EIP-1559 / Kelly (1998) shadow prices**, sheds low-value speculative spam before execution, solves **Pinhas Naor's (1969) exact M/M/1 queue admission toll**, and computes a per-token shadow price `$\lambda_t$` that a context compiler such as `kantor` can read.

![pigou congestion storm money shot](./assets/money-shot.svg)

---

## Live Terminal Session

![pigou benchmark terminal capture](./assets/demo.svg)

This image is the benchmark's real output. [`docs/demo/capture.py`](./docs/demo/capture.py) runs the command and draws what it prints, so the image can be refreshed after a change. With the virtual environment from the Quickstart below active, run

```sh
python docs/demo/capture.py --out assets/demo.svg --title "pigou congestion storm benchmark" --shown-command "python benchmarks/bench_congestion_storm.py" -- python benchmarks/bench_congestion_storm.py
```

---

## Installation

The `pigou` crate and Python package are not published to crates.io or PyPI yet; install from GitHub.

### Rust (from git, zero Python dependencies)

```bash
cargo add pigou --git https://github.com/david-engelmann/pigou
```

### Python (build from a clone)

```bash
python3 -m venv .venv
./.venv/bin/pip install maturin
./.venv/bin/maturin develop --release --manifest-path crates/pigou-py/Cargo.toml
```

---

## Quickstart

The Python module is built from a clone into a virtual environment.

```sh
python3 -m venv .venv
source .venv/bin/activate
pip install maturin
maturin develop --release --manifest-path crates/pigou-py/Cargo.toml
```

Then, with that environment active:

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
print(res.admitted_ids, f"{lambda_t:.6f}")
```

Output:

```text
['urgent_fix'] 0.000376
```

The low-value retry is turned away because its value of 0.9 is below its toll. [`examples/quickstart.py`](./examples/quickstart.py) runs a longer version of this flow.

[`examples/price_loop.py`](./examples/price_loop.py) reports four epochs of usage to `observe_epoch` and prints each price next to the update formula, then prices one request with `evaluate_request`, which changes no state.

```sh
python examples/price_loop.py
```

Output:

```text
epoch 1: usage   95,000, price 0.001000 -> 0.001034 (formula 0.001034), utilization 0.95
epoch 2: usage   95,000, price 0.001034 -> 0.001069 (formula 0.001069), utilization 0.95
epoch 3: usage   75,000, price 0.001069 -> 0.001069 (formula 0.001069), utilization 0.75
epoch 4: usage   50,000, price 0.001069 -> 0.001025 (formula 0.001025), utilization 0.50
quote for summarize: admitted=True, toll 4.101, tip 0.500, surplus 0.899
epoch unchanged by the quote: 4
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

Stability & tenant-budget leg (0.4.0)
Storm loops at unit elasticity: input_tpm gain=0.18 monotone, kv_blocks gain=0.18 monotone, tool_slots gain=0.18 monotone
Closed-loop step load (s=0.18): converged to |ln p| < 1e-6 at epoch 67
Tenant burst (cap 10.0, payment 6.0): admitted 1 of 3, budget rejections 2
```

<!-- bench-provenance:start -->
> **Library time:** median **91.96 ms** (IQR 84.50 to 147.74 ms) over 5 runs · median wall 376.19 ms · AMD EPYC 9D25 (shared VM) · rustc 1.91.1 · Python 3.12.3 · measured at parent 208c078 · [raw results](./benchmarks/results/latest.json)
<!-- bench-provenance:end -->

## Step-Size Stability Bounds and Tenant Budgets (0.4.0)

A price loop is only useful if it settles. Linearizing the update around its fixed point gives the multiplier `1 - s·ε`, where `s` is the dimension's `step_size` and `ε` is the demand elasticity at the fixed point, so the loop converges iff `s·ε < 2`, and converges without overshoot iff `s·ε <= 1`. `classify_step_size`, `max_stable_step_size` (`2/ε`), `max_monotone_step_size` (`1/ε`), and `CongestionController::stability_report` expose that bound per dimension. The tests in [`crates/pigou/tests/phase2_stability_budgets.rs`](./crates/pigou/tests/phase2_stability_budgets.rs) drive the real loop under isoelastic demand. Inside the bound the price converges, monotone or damped. At gain 3.2 the loop keeps cycling instead of settling, so the tests also show the bound being crossed. The storm controller's loops sit at gain 0.18 under unit elasticity, deep in the monotone region.

`set_tenant_budget(tenant_id, cap)` caps a tenant's total admitted spend per epoch (base tolls plus effective tips) across all its requests in one `clear_epoch`. Requests that would cross the cap are rejected with the new `tenant_budget_exhausted` reason and consume no capacity; tenants without a registered budget and untenanted requests are unaffected. Budgets persist through the binary snapshot (older snapshots without the section still load, with no caps).

[`examples/stability_and_budgets.py`](./examples/stability_and_budgets.py) classifies three step sizes, reads the stability report for a two-resource controller, and caps one tenant at 10.0 per epoch. With the virtual environment from the Quickstart active, run

```sh
python examples/stability_and_budgets.py
```

Output:

```text
step 0.18 at elasticity 1.0: monotone
step 1.5 at elasticity 1.0: damped_oscillation
step 3.2 at elasticity 1.0: unstable
largest stable step at elasticity 1.0: 2.00
input_tpm: gain 0.18, monotone, max stable step 2.00
kv_blocks: gain 1.50, damped_oscillation, max stable step 0.80
batch_0      admitted=True  paid  6.400 reason=None
batch_1      admitted=False paid  0.000 reason=tenant_budget_exhausted
batch_2      admitted=False paid  0.000 reason=tenant_budget_exhausted
interactive  admitted=True  paid  4.400 reason=None
budget rejections: 2
```

---

## The Agent Economics Suite

Each library implements one mechanism for one decision an autonomous agent system makes repeatedly.

| Library | Mechanism |
| :--- | :--- |
| [`chow`](https://github.com/david-engelmann/chow) | Costly state verification, Bellman cascades, and spot-audit scheduling |
| [`wald`](https://github.com/david-engelmann/wald) | Anytime-valid betting e-processes, confidence sequences, and drift detectors |
| [`brierbook`](https://github.com/david-engelmann/brierbook) | Correlation-discounted judge markets, calibration reports, and Bayesian Truth Serum |
| [`kantor`](https://github.com/david-engelmann/kantor) | Shadow-priced, dependency-closed context compilation and submodular overlap discounting |
| [`deror`](https://github.com/david-engelmann/deror) | Non-monetary karma clearinghouse, matching, advance locks, and deadlock netting |
| **`pigou`** *(this repo)* | Multi-resource congestion tolls, per-tenant budget caps, and queue admission pricing |
| [`weitzman`](https://github.com/david-engelmann/weitzman) | Pandora's Box reservation prices, conjugate prior updates, and sequential search |
| [`harsanyi`](https://github.com/david-engelmann/harsanyi) | Counterfactual DAG Shapley credit attribution, Owen sampling, and step pruning |
| [`vickrey`](https://github.com/david-engelmann/vickrey) | Second-score procurement auctions, optimal reserve scores, VCG, and escrows |
| [`kamenica`](https://github.com/david-engelmann/kamenica) | Rational-inattention channel frontier compression and persuasion auditing |
| [`walras`](https://github.com/david-engelmann/walras) | Fisher, CES, and Arrow-Debreu general equilibrium clearing with KKT certificates |
| [`scalepan`](https://github.com/david-engelmann/scalepan) | Pre-registered benchmarks comparing each mechanism against strong baselines |

---
## License

MIT License. Copyright (c) 2026 David Engelmann. See [LICENSE](./LICENSE).
