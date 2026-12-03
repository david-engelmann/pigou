# How pigou works, with numbers

This page works two calls by hand. The first is the README quickstart's `clear_epoch`. The second is a small `naor_toll` case. The Python block at the end of the page prints each result, and the steps in between can be checked by hand. The code is in [`crates/pigou/src/lib.rs`](../crates/pigou/src/lib.rs).

## Clearing one epoch

The quickstart has two resources.

| Resource | Capacity | Target utilization | Target load | Price |
| :--- | ---: | ---: | ---: | ---: |
| `input_tpm` | 168,000 | 0.75 | 126,000 | 0.00025 |
| `kv_blocks` | 672 | 0.75 | 504 | 0.03 |

A request's base toll is the sum of each demand times that resource's current price.

| Request | Value | Demands | Base toll | Result |
| :--- | ---: | :--- | ---: | :--- |
| `urgent_fix` | 48.0 | 7,000 tpm, 24 blocks | 7,000 x 0.00025 + 24 x 0.03 = 1.75 + 0.72 = 2.47 | admitted |
| `spec_retry` | 0.9 | 8,000 tpm, 28 blocks | 8,000 x 0.00025 + 28 x 0.03 = 2.00 + 0.84 = 2.84 | rejected, `below_base_fee` |

`spec_retry` is worth 0.9 and its toll is 2.84, so it is turned away before ranking. `urgent_fix` offers a tip of 6.0. The tip is capped at the request's surplus, which is 48.0 minus 2.47, so the full 6.0 stands and it pays 2.47 + 6.00 = 8.47.

Prices then move using only the admitted usage. The default `step_size` is 0.125, and each price is multiplied by `exp(step_size * (usage - target) / target)`.

- `input_tpm` has usage 7,000 against a target of 126,000. The factor is exp(0.125 x (7,000 - 126,000) / 126,000) = exp(-0.11806) = 0.88864, so the price becomes 0.00025 x 0.88864 = 0.00022216.
- `kv_blocks` has usage 24 against a target of 504. The factor is exp(0.125 x (24 - 504) / 504) = exp(-0.11905) = 0.88777, so the price becomes 0.03 x 0.88777 = 0.026633.

Both resources ran far below target, so both prices fall. The rejected request's demand never reaches the update, so a flood of low-value requests cannot push prices up.

## Queue admission with `naor_toll`

`naor_toll` models one server as an M/M/1 queue. Take arrivals at rate 4 per unit time, service at rate 5, a reward of 3 for each completed task and a waiting cost of 2 per unit time in the system.

An arrival who finds k tasks already in the system expects to spend (k + 1) / 5 time units there, which costs (k + 1) x 2 / 5 = 0.4 x (k + 1). Acting alone it joins whenever the reward of 3 covers that cost, which holds up to k = 6. So self-interested arrivals let the system grow to 7 tasks. That is `selfish_threshold`, computed as floor(3 x 5 / 2) = 7.

Each arrival ignores the delay it adds for everyone behind it. With a cap of n tasks the queue is in state j with probability proportional to 0.8^j, where 0.8 = 4 / 5. Total welfare per unit time is the reward rate for admitted arrivals minus the waiting cost of the average number in the system.

W(n) = 3 x 4 x (1 - P(full)) - 2 x L(n)

For n = 3 the weights are 1, 0.8, 0.64 and 0.512, which sum to 2.952. So P(full) = 0.512 / 2.952 = 0.1734 and L(3) = (0.8 + 2 x 0.64 + 3 x 0.512) / 2.952 = 1.2249. That gives W(3) = 12 x 0.8266 - 2 x 1.2249 = 7.4688.

| Cap n | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| W(n) | 5.7778 | 7.1475 | 7.4688 | 7.4117 | 7.1975 | 6.9190 | 6.6207 |

Welfare peaks at n = 3, which is `optimal_threshold`. Capping the queue there instead of at 7 raises welfare from 6.6207 to 7.4688. The gain of 0.8481 is `deadweight_loss_recovered`.

An entry toll gets self-interested arrivals to stop at 3 on their own. With a toll t an arrival joins when 3 - t covers 0.4 x (k + 1). Any toll between 3 - 4 x 0.4 = 1.40 and 3 - 3 x 0.4 = 1.80 makes them stop at 3 tasks. `toll_low` and `toll_high` are those ends, and `optimal_toll` is the midpoint, 1.60.

## Check it yourself

With the environment from the README's [Python build](../README.md#python-build-from-a-clone) active, this block prints each result above.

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
for d in res.decisions:
    print(d.request_id, d.admitted, f"toll {d.base_toll:.2f}", f"tip {d.effective_tip:.2f}", f"pays {d.total_payment:.2f}", d.rejection_reason)
prices = res.next_quote.resource_prices
print(f"next prices {prices['input_tpm']:.8f} {prices['kv_blocks']:.6f}")

s = pigou.naor_toll(arrival_rate=4.0, service_rate=5.0, service_reward=3.0, waiting_cost=2.0)
print(s.selfish_threshold, s.optimal_threshold, f"{s.toll_low:.2f} {s.optimal_toll:.2f} {s.toll_high:.2f}")
print(f"welfare {s.social_welfare_selfish:.4f} -> {s.social_welfare_optimal:.4f}, recovered {s.deadweight_loss_recovered:.4f}")
```

Output:

```text
urgent_fix True toll 2.47 tip 6.00 pays 8.47 None
spec_retry False toll 2.84 tip 0.00 pays 0.00 below_base_fee
next prices 0.00022216 0.026633
7 3 1.40 1.60 1.80
welfare 6.6207 -> 7.4688, recovered 0.8481
```
