<div align="center">

![pigou, value-ordered queue admission to prevent 429 retry storms](https://raw.githubusercontent.com/david-engelmann/pigou/main/assets/banner.jpg)

# pigou

**Prevent 429 retry storms across AI agent fleets using priority admission and dynamic congestion pricing**

[![CI](https://github.com/david-engelmann/pigou/actions/workflows/ci.yml/badge.svg)](https://github.com/david-engelmann/pigou/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/pigou?style=flat-square&color=F59E0B)](https://crates.io/crates/pigou)
[![docs.rs](https://img.shields.io/docsrs/pigou?style=flat-square)](https://docs.rs/pigou)
[![PyPI](https://img.shields.io/pypi/v/pigou?style=flat-square&color=3776AB)](https://pypi.org/project/pigou/)
[![Python 3.9+](https://img.shields.io/badge/python-3.9%2B%20(abi3)-3776AB?style=flat-square&logo=python&logoColor=white)](https://github.com/david-engelmann/pigou/blob/main/crates/pigou-py/pyproject.toml)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-10B981?style=flat-square&logo=rust)](https://github.com/david-engelmann/pigou/blob/main/crates/pigou/src/lib.rs)
[![License: MIT](https://img.shields.io/badge/license-MIT-F59E0B?style=flat-square)](https://github.com/david-engelmann/pigou/blob/main/LICENSE)

[**The Problem**](#the-problem) · [**Did It Work?**](#did-it-actually-work) · [**Quickstart**](#30-second-quickstart) · [**Docs**](#install--docs)

</div>

---

## The Problem

During an agent fan-out storm, a blind FIFO queue admits speculative background retries right alongside critical interactive user fixes. Both hit rate limits, trigger `429 Too Many Requests`, and retry in a death spiral (`11,295` failed retries in our 24-agent sim). Static per-agent quotas stop storms only by blocking `88%` of urgent work.

`pigou` clears each epoch by ordering requests by value-plus-tip inside hard multi-resource capacities (`input_tpm`, `kv_blocks`, `tool_slots`) and adjusts a base fee using observed utilization.

## Did It Actually Work?

**Verdict: Loss vs value-sorted greedy admission (`-1,675.9` welfare across 5 seeds; `-----`). Role: reference / teaching implementation of EIP-1559 admission and Naor congestion tolls.**

![pigou vs strong simple capacity baselines](https://raw.githubusercontent.com/david-engelmann/pigou/main/assets/money-shot.svg)

In the pre-registered [`scalepan` v0.5 audit](https://github.com/david-engelmann/scalepan/blob/main/docs/results.md) (5 fixed SplitMix64 seeds on the 24-agent, 300-epoch, 2-storm workload):

| Controller (300 epochs, hard local cap) | Mean Welfare (5 Seeds) | Seed 0 (`20261129`) | Margin vs `pigou` (5-Seed Spread) | Rate-Limit 429s |
| :--- | :--- | :--- | :--- | :--- |
| **Value-sorted greedy** *(strongest baseline)* | **65,846.2** | **66,811.7** | **baseline wins by +1,675.9** (`+1,591.6` to `+1,727.8`) | **0** |
| **`pigou` (EIP-1559 + tips)** | 64,170.3 | 65,220.1 | **`-1,675.9`** (`-1,727.8` to `-1,591.6`, `-----`) | **0** |
| Drop-overflow FIFO (no retry decay) | 64,130.4 | 65,182.3 | `+39.9` (`pigou` minus FIFO) | **0** |
| Retrying FIFO (old retry-storm baseline) | 48,306.7 | 48,818.3 | `+15,863.6` | 11,295 (seed 0) |

**Assumptions & honest takeaways:**
- **`0` 429 errors is NOT unique to congestion pricing:** Any local capacity guard that checks `used + demand <= cap` before dispatch gets `0` rate-limit errors (`drop_overflow_fifo` and `value_sorted_greedy` both hit `0`).
- **Dynamic tolls and tenant caps did not add welfare (`scalepan` Q13/Q15/S2):** Closing `observe_epoch` raised the price to `0.101`, which did not bind task values (`[5, 50]`), Naor tolls recovered `0.0000`-`0.0002` deadweight loss on tested queues, and strict tenant caps (`12.0`) dropped welfare from `703.2` to `339.8`.
- **Q17 stability check (`scalepan` `externality_stability.json`):** Elasticity at S2's operating point is identically `0.0` (minimum value density `0.3467` exceeds price peak `0.10064`), so the package classifiers refuse `0.0` and the registered theory step-size arms are unmeasurable while step `0.125` reproduces `624.04`/epoch.
- **When to use it:** Treat `pigou` as a reference implementation of EIP-1559 dual-price updates, Naor tolls, and Kelly sharing; in a centralized gateway queue, plain value-sorted admission beats it.

## 30-Second Quickstart

```sh
pip install pigou   # Python 3.9+ (prebuilt wheels)
cargo add pigou   # Rust
```

**Rust:**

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

**Python:**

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
print(res.admitted_ids)
```

<details>
<summary>Terminal session recording</summary>

![pigou live terminal session](https://raw.githubusercontent.com/david-engelmann/pigou/main/assets/demo.svg)

</details>

## Install & Docs

**Rust** (`crates/pigou`):

```sh
cargo add pigou
```

Or in `Cargo.toml`:

```toml
[dependencies]
pigou = "0.4"
```

**Python 3.9+** (`crates/pigou-py`):

```sh
pip install pigou
```

Prebuilt wheels for Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `aarch64`), and Windows (`x64`) are also attached to [GitHub Releases](https://github.com/david-engelmann/pigou/releases/latest). Or build from source:

```sh
python3 -m venv .venv
./.venv/bin/pip install maturin
./.venv/bin/maturin develop --release --manifest-path crates/pigou-py/Cargo.toml
```

**Documentation:**
- [How it works](https://github.com/david-engelmann/pigou/blob/main/docs/how-it-works.md): How epoch clearing, base fees, and tenant caps interact
- [Math spec](https://github.com/david-engelmann/pigou/blob/main/docs/math.md): EIP-1559 fee updates, step-size stability, and Naor queueing tolls
- [API reference](https://github.com/david-engelmann/pigou/blob/main/docs/api.md): CongestionController, Naor optimizer, and Kelly bandwidth allocator
- [Benchmark JSON](https://github.com/david-engelmann/pigou/blob/main/benchmarks/results/latest.json): 24-agent congestion storm and stability test metrics

## The Agent Economics Suite

| Library | What it does |
| :--- | :--- |
| [`chow`](https://github.com/david-engelmann/chow) | Decide when to trust, verify, or block agent actions using tiered verification thresholds and spot audits |
| [`wald`](https://github.com/david-engelmann/wald) | Early stopping for AI evals and drift monitors using anytime-valid sequential e-processes |
| [`brierbook`](https://github.com/david-engelmann/brierbook) | Aggregate AI judge scores using Brier scoring, correlation discounting, and Bayesian Truth Serum |
| [`kantor`](https://github.com/david-engelmann/kantor) | Pack high-value chunks into an LLM context budget using shadow pricing, dependency closure, and deduplication |
| [`deror`](https://github.com/david-engelmann/deror) | Schedule shared locks across AI agents using karma credits, stable matching, and deadlock cycle netting |
| **`pigou`** *(this repo)* | Prevent 429 retry storms across AI agent fleets using priority admission and dynamic congestion pricing |
| [`weitzman`](https://github.com/david-engelmann/weitzman) | Order model and tool calls and stop early using Weitzman's Pandora's Box reservation prices |
| [`harsanyi`](https://github.com/david-engelmann/harsanyi) | Attribute credit and prune deadweight steps in multi-agent DAGs using Shapley values |
| [`vickrey`](https://github.com/david-engelmann/vickrey) | Pick the best agent bid and verify delivery using truthful VCG auctions and refundable deposits |
| [`kamenica`](https://github.com/david-engelmann/kamenica) | Compress agent telemetry and audit misleading summaries using rational inattention and Bayesian persuasion |
| [`walras`](https://github.com/david-engelmann/walras) | Allocate shared GPU, token, and review budgets across agent teams using Fisher market equilibrium |
| [`cambist`](https://github.com/david-engelmann/cambist) | Unified v1.0.0 umbrella crate (`cargo add cambist`, `pip install cambist`), 6-stage `ClearingFloor`, and [live WASM playground](https://david-engelmann.github.io/cambist/) |
| [`scalepan`](https://github.com/david-engelmann/scalepan) | Pre-registered benchmark suite and [static empirical report site](https://david-engelmann.github.io/scalepan/) comparing agent-economics libraries against strong simple baselines on shared random streams |

## License

MIT. Copyright (c) 2026 David Engelmann. See [LICENSE](https://github.com/david-engelmann/pigou/blob/main/LICENSE).
