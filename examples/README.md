# pigou examples

Each Python example runs against the bindings built as in the README's [Python build](../README.md#python-build-from-a-clone). Run one with `python examples/<name>.py`.

| Example | What it shows |
| :--- | :--- |
| [quickstart.py](./quickstart.py) | One `clear_epoch` with two resources, the `kantor_shadow_price` summary, a `naor_toll` schedule and a `kelly_allocate` split |
| [price_loop.py](./price_loop.py) | Four epochs of `observe_epoch` with each price checked against the update formula, then a read-only `evaluate_request` quote |
| [stability_and_budgets.py](./stability_and_budgets.py) | Step-size stability classes, `stability_report` per dimension and a per-tenant budget cap |
| [busy_epoch.py](./busy_epoch.py) | Six requests competing for more capacity than one epoch has: every decision, the epoch's accounting and the next quote |

The Rust example is [crates/pigou/examples/quickstart.rs](../crates/pigou/examples/quickstart.rs). Run it with `cargo run --example quickstart -p pigou`.

[docs/how-it-works.md](../docs/how-it-works.md) works the quickstart tolls and a `naor_toll` case by hand.

## A busy epoch

```sh
python examples/busy_epoch.py
```

Output:

```text
hotfix        admitted=True  toll  4.400  tip 4.000  paid  8.400  surplus 35.600  reason=None
chat_turn     admitted=True  toll  1.600  tip 1.000  paid  2.600  surplus 10.400  reason=None
batch_eval    admitted=False toll  7.600  tip 0.000  paid  0.000  surplus  0.000  reason=capacity_exhausted
summary       admitted=True  toll  3.000  tip 0.800  paid  3.800  surplus  5.000  reason=None
long_context  admitted=True  toll  7.000  tip 2.000  paid  9.000  surplus 23.000  reason=None
retry         admitted=False toll  2.500  tip 0.000  paid  0.000  surplus  0.000  reason=below_base_fee
admitted: ['hotfix', 'chat_turn', 'summary', 'long_context']
rejected below fee: 1, out of capacity: 1
admitted usage: {'input_tpm': 32000.0, 'kv_blocks': 64.0}
tolls burned 16.000  tips paid 7.800  realized net welfare 90.000
next epoch 1: prices {'input_tpm': 0.0004, 'kv_blocks': 0.052127}
utilization {'input_tpm': 0.8, 'kv_blocks': 1.0} overloaded ['kv_blocks']
```

Each base toll is demand times price summed over both resources. For `hotfix` that is 9,000 x 0.0004 + 16 x 0.05 = 4.400. `retry` is worth 1.5 against a toll of 2.500, so it is rejected below the fee. The other five are ranked by tip divided by their summed share of capacity. That gives `hotfix` 4 / (0.225 + 0.25) = 8.42, `chat_turn` 5.00, `long_context` 2.54, `summary` 2.37 and `batch_eval` 0.65. Admitted in that order, the first four use all 64 KV blocks, so `batch_eval` is rejected for capacity even though it is worth more than `summary`, because it bid less per unit of capacity. Realized net welfare is the sum of the admitted values, 40 + 12 + 8 + 30 = 90. KV blocks ran at 100% against a 75% target, so their price rises by a factor of exp(0.125 x (1.0 - 0.75) / 0.75) to 0.052127. Input tokens ran exactly at target and keep their price.
