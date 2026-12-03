# pigou API reference

All items live in [`crates/pigou/src/lib.rs`](../crates/pigou/src/lib.rs). Every fallible call returns `Result<_, PigouError>`, and the Python bindings raise `ValueError` with the same message. Python names match the Rust ones, and the defaults below are the Python keyword defaults from [`__init__.pyi`](../crates/pigou-py/python/pigou/__init__.pyi).

## Prices

### `ResourceDimension::new(id, capacity, target_utilization, min_price, max_price, step_size, initial_price)`

One shared resource such as tokens per minute or KV-cache blocks. `id` must be non-empty, `capacity` finite and `> 0`, `target_utilization` in `(0, 1)`, `0 < min_price <= max_price`, `step_size` in `(0, 2]`, and `initial_price`, when given, in `[min_price, max_price]`. `target_load()` returns `target_utilization * capacity`. Python defaults are `target_utilization=0.80`, `min_price=1e-6`, `max_price=1e6`, `step_size=0.125`, `initial_price=None`.

### `CongestionController::new(dimensions, base_token_price)`

Needs at least one dimension, unique ids, and `base_token_price` finite and `>= 0` (Python default `0.0`). Read-only accessors are `epoch()`, `base_token_price()` and `dimensions()`.

### `quote()`

Returns an `EpochQuote` with `epoch`, `resource_prices`, `utilizations`, `composite_token_price`, `max_utilization` and `overloaded_resources`.

### `observe_epoch(&usage)`

Records usage per resource (each finite and `>= 0`, ids must exist) and moves every price by

```text
price_next = clamp(price * exp(step_size * (usage - target_load) / target_load), min_price, max_price)
```

Returns the new `EpochQuote`.

### `kantor_shadow_price(token_weights)`

Returns `base_token_price + sum(weight_r * price_r)`. With no weights, a dimension named `input_tpm` or `tokens` gets weight 1.0, and if neither exists every dimension gets weight 1.0. Pass weights to convert other resources into token units, for example `1 / 256` KV blocks per token. Weights must be finite and `>= 0`.

## Stability bounds

Around its fixed point, where usage equals the target load, one dimension's price update has the multiplier `1 - step_size * elasticity`. Here `elasticity` is the demand elasticity at that point, `-(p / u) * du / dp`, and `gain = step_size * elasticity`.

| `gain` | Class (`StepStability`, a string in Python) | Behavior |
| :--- | :--- | :--- |
| `<= 1` | `"monotone"` | Converges without overshoot |
| between 1 and 2 | `"damped_oscillation"` | Converges with shrinking overshoot |
| `= 2` | `"marginal_period_two"` | Boundary case, a period-2 cycle in the linearized loop |
| `> 2` | `"unstable"` | Settles into a persistent cycle against the price clamps |

Gains within `1e-12` of 1 or 2 count as the boundary class.

### `classify_step_size(step_size, elasticity)`

Returns the class above. Both inputs must be finite and `> 0`.

### `max_stable_step_size(elasticity)` and `max_monotone_step_size(elasticity)`

Return `2 / elasticity`, the exclusive upper bound for convergence, and `1 / elasticity`, the largest step size with no overshoot. `elasticity` must be finite and `> 0`.

### `stability_report(&elasticities)`

Takes one elasticity per dimension id and returns one `DimensionStability` per dimension with `resource_id`, `step_size`, `elasticity`, `gain`, `classification`, `max_stable_step_size` and `max_monotone_step_size`. An unknown id or a missing dimension is an error, so the report never leaves a dimension out.

## Clearing an epoch

### `AdmissionRequest::new(id, value, demands, priority_tip)`

One request. `id` must be non-empty, `value` and `priority_tip` finite and `>= 0` (Python default `priority_tip=0.0`), and each demand finite and `>= 0`.

### `AdmissionRequest::with_tenant(id, tenant_id, value, demands, priority_tip)`

The same request charged to a tenant. `tenant_id` must be non-empty. In Python, pass `tenant_id=` to `AdmissionRequest(...)`. A request made without a tenant has an empty `tenant_id` and is never budget capped.

### `evaluate_request(&request)`

Prices one request against current prices without changing state. Returns an `AdmissionDecision`.

### `clear_epoch(&requests, enforce_hard_caps)`

1. Each request's base toll is the sum over its demands of `demand * price`.
2. With `enforce_hard_caps`, a request whose demand on any resource is above that resource's capacity is rejected as `ExceedsSingleEpochCapacity`.
3. A request whose value is below its toll is rejected as `BelowBaseFee`.
4. The rest are ranked by effective tip, which is the tip capped at `value - toll`, divided by the request's summed share of each capacity. Ties break by surplus density, then input order. In that order, with `enforce_hard_caps`, a request that no longer fits in the remaining capacity is rejected as `CapacityExhausted`. Without hard caps every remaining request fits.
5. A request whose tenant has a budget is also rejected as `TenantBudgetExhausted` when its payment (toll plus effective tip) would take the tenant's admitted spend in this call above the cap. A budget rejection uses no capacity.
6. Prices update from the admitted usage only.

Duplicate request ids and unknown resource ids are errors. Python default is `enforce_hard_caps=True`.

`EpochClearResult` fields are `epoch`, `decisions`, `admitted_ids`, `rejected_below_fee`, `rejected_capacity`, `rejected_tenant_budget`, `admitted_usage`, `total_base_tolls_burned`, `total_tips_paid`, `realized_net_welfare` and `next_quote`. Each `AdmissionDecision` has `request_id`, `admitted`, `base_toll`, `effective_tip`, `total_payment`, `net_surplus` and `rejection_reason` (a `RejectionReason`, a string such as `"below_base_fee"` in Python, or none when admitted).

`to_bytes()` and `from_bytes(bytes)` save and restore the controller, including current prices, epoch and tenant budgets. Snapshots written before 0.4.0 load with no budgets. Python also supports pickling.

## Tenant budgets

### `set_tenant_budget(tenant_id, cap)`

Sets or replaces a tenant's cap on admitted spend per `clear_epoch` call. `tenant_id` must be non-empty and `cap` finite and `>= 0`. `tenant_budget(tenant_id)` returns the cap if one is set, `remove_tenant_budget(tenant_id)` removes it and returns the old cap, and `tenant_budgets()` returns every cap by tenant. `evaluate_request` does not consult budgets.

## Queue admission

### `naor_toll(arrival_rate, service_rate, service_reward, waiting_cost)`

For an M/M/1 server with arrival rate `arrival_rate`, service rate `service_rate`, a reward of `service_reward` per completed task and a cost of `waiting_cost` per unit of time in the system (all finite and `> 0`), returns a `NaorSchedule` with

| Field | Meaning |
| :--- | :--- |
| `selfish_threshold` | Longest queue a self-interested arrival would join, `floor(service_reward * service_rate / waiting_cost)`, capped at 10,000,000 |
| `optimal_threshold` | Queue length that maximizes total welfare, never above the selfish one |
| `optimal_toll`, `toll_low`, `toll_high` | The range of entry tolls that make self-interested arrivals stop at the optimal threshold, and its midpoint as the reported toll (zero when no toll is needed) |
| `social_welfare_optimal`, `social_welfare_selfish` | Steady-state welfare at each threshold |
| `deadweight_loss_recovered` | Optimal welfare minus selfish welfare, floored at zero |

## Fair shares

### `kelly_allocate(weights, capacity, min_rates, max_rates)`

Maximizes `sum(w_i * ln(x_i))` subject to `sum(x_i) <= capacity` and `min_i <= x_i <= max_i`. Weights must be finite and `> 0`, capacity finite and `> 0`, bounds the same length as weights with `0 <= min <= max` and `max > 0`, and the minimums must fit within capacity. Python defaults are `min_rates=None`, `max_rates=None`. Returns a `KellyAllocation` with `rates`, `shadow_price`, `total_allocated` and `social_log_welfare`.

## Errors

`PigouError` has one variant per failure, each with a message naming the bad input. See the `#[error(...)]` attributes near the top of [`lib.rs`](../crates/pigou/src/lib.rs) for the full list.
