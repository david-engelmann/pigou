# pigou docs

This folder documents the `pigou` crate and its Python bindings. Every page names the function in [`crates/pigou/src/lib.rs`](../crates/pigou/src/lib.rs) that does the work, so you can read the code behind each statement.

## Install

```sh
pip install pigou   # Python 3.9+ (prebuilt wheels)
cargo add pigou   # Rust
```

| Page | What it covers |
| :--- | :--- |
| [api.md](./api.md) | Each public type and function, its inputs, its result fields and the errors it returns |
| [how-it-works.md](./how-it-works.md) | The quickstart tolls, the price update and a `naor_toll` case worked by hand, with a block that prints each number |
| [../examples/README.md](../examples/README.md) | An index of the examples |
| [../README.md](../README.md) | Plain-English overview, benchmark chart, quickstart, and suite links |
| [../crates/pigou/examples/quickstart.rs](../crates/pigou/examples/quickstart.rs) | The Rust example shown in the README |
| [../examples/quickstart.py](../examples/quickstart.py) | The same flow through the Python bindings |
| [../examples/price_loop.py](../examples/price_loop.py) | `observe_epoch` moving one price toward its target, checked against the update formula, and a read-only `evaluate_request` quote |
| [../examples/stability_and_budgets.py](../examples/stability_and_budgets.py) | Step-size stability classes, the per-dimension stability report and a per-tenant budget cap |
| [../examples/busy_epoch.py](../examples/busy_epoch.py) | An overloaded `clear_epoch` with every decision and the epoch's accounting, explained in [../examples/README.md](../examples/README.md#a-busy-epoch) |
| [../crates/pigou/tests/phase2_stability_budgets.rs](../crates/pigou/tests/phase2_stability_budgets.rs) | Tests that drive the real price loop to check the stability bound, and the tenant budget rules |
| [../benchmarks/bench_congestion_storm.py](../benchmarks/bench_congestion_storm.py) | The benchmark script, with recorded results in [../benchmarks/results/latest.json](../benchmarks/results/latest.json) |
| [demo/capture.py](./demo/capture.py) | Renders a real command's output to an SVG, used for [../assets/demo.svg](../assets/demo.svg) |
| [../CHANGELOG.md](../CHANGELOG.md) | Changes by release |
| [../CONTRIBUTING.md](../CONTRIBUTING.md) | Local checks to run before a pull request |
| [math.md](./math.md) | Formal equations, decision rules, and theoretical guarantees |

Running `cargo doc --no-deps -p pigou --open` builds the API reference locally from the `///` comments in the source.

## How it works

1. **Prices per resource.** Each `ResourceDimension` has a capacity, a target utilization and a price. After each epoch the price is multiplied by `exp(step_size * (usage - target) / target)` and clamped to `[min_price, max_price]`, so it rises when usage runs above target and falls when it runs below. See `observe_epoch` in [api.md](./api.md#prices).
2. **Clearing an epoch.** `clear_epoch` charges each request the sum of its demands times the current prices. Requests worth less than that toll are rejected. The rest are ranked by their tip (capped at their surplus) divided by their share of capacity, then admitted in that order while they still fit within capacity when hard caps are on. Prices then update from the usage that was actually admitted, so rejected requests cannot move them. See [api.md](./api.md#clearing-an-epoch).
3. **Queue admission.** `naor_toll` treats one server as an M/M/1 queue and finds the queue length past which new arrivals should be turned away to maximize total welfare, compared with the longer queue that self-interested arrivals would accept, plus the entry toll that gets them to the shorter cutoff. See [api.md](./api.md#queue-admission).
4. **Fair shares.** `kelly_allocate` splits a capacity across weighted streams to maximize the weighted sum of log rates, within optional per-stream minimum and maximum rates. See [api.md](./api.md#fair-shares).
5. **Stability bounds.** A price loop with step size `s` facing demand elasticity `e` converges when `s * e < 2` and converges without overshoot when `s * e <= 1`. `classify_step_size`, `max_stable_step_size`, `max_monotone_step_size` and `stability_report` compute these bounds. See [api.md](./api.md#stability-bounds).
6. **Tenant budgets.** `set_tenant_budget` caps what one tenant can spend in a single `clear_epoch` call, summed over its requests. Requests past the cap are rejected and take no capacity. See [api.md](./api.md#tenant-budgets).
