# pigou examples

Each Python example runs against the bindings built as in the README's [Python build](../README.md#python-build-from-a-clone). Run one with `python examples/<name>.py`.

| Example | What it shows |
| :--- | :--- |
| [quickstart.py](./quickstart.py) | One `clear_epoch` with two resources, the `kantor_shadow_price` summary, a `naor_toll` schedule and a `kelly_allocate` split |
| [price_loop.py](./price_loop.py) | Four epochs of `observe_epoch` with each price checked against the update formula, then a read-only `evaluate_request` quote |
| [stability_and_budgets.py](./stability_and_budgets.py) | Step-size stability classes, `stability_report` per dimension and a per-tenant budget cap |

The Rust example is [crates/pigou/examples/quickstart.rs](../crates/pigou/examples/quickstart.rs). Run it with `cargo run --example quickstart -p pigou`.

[docs/how-it-works.md](../docs/how-it-works.md) works the quickstart tolls and a `naor_toll` case by hand.
