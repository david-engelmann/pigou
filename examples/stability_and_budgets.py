"""Check that price loops settle, and cap one tenant's spend per epoch.

A price loop multiplies its price by about `1 - step_size * elasticity`
near its target, so it settles when that gain is below 2 and settles
without overshoot when the gain is at most 1. `stability_report` reads
each dimension's gain for the elasticities you give it.

The second part caps tenant "batch" at 10.0 per epoch. Each of its three
requests pays 6.40 in tolls and tips, so the first fits under the cap and
the other two are rejected with the reason "tenant_budget_exhausted". The
untenanted request is not affected by the cap.
"""

from __future__ import annotations

import pigou


def main() -> None:
    for s, e in [(0.18, 1.0), (1.5, 1.0), (3.2, 1.0)]:
        print(f"step {s} at elasticity {e}: {pigou.classify_step_size(s, e)}")
    print(f"largest stable step at elasticity 1.0: {pigou.max_stable_step_size(1.0):.2f}")

    dims = [
        pigou.ResourceDimension("input_tpm", capacity=100_000.0, target_utilization=0.75, step_size=0.18, initial_price=0.0005),
        pigou.ResourceDimension("kv_blocks", capacity=500.0, target_utilization=0.75, step_size=0.6, initial_price=0.02),
    ]
    ctrl = pigou.CongestionController(dims)
    for row in ctrl.stability_report({"input_tpm": 1.0, "kv_blocks": 2.5}):
        print(f"{row.resource_id}: gain {row.gain:.2f}, {row.classification}, max stable step {row.max_stable_step_size:.2f}")

    ctrl.set_tenant_budget("batch", 10.0)
    requests = [
        pigou.AdmissionRequest(f"batch_{i}", value=40.0, demands={"input_tpm": 8_000.0, "kv_blocks": 20.0}, priority_tip=2.0, tenant_id="batch")
        for i in range(3)
    ] + [pigou.AdmissionRequest("interactive", value=40.0, demands={"input_tpm": 8_000.0, "kv_blocks": 20.0})]
    res = ctrl.clear_epoch(requests)
    for d in res.decisions:
        print(f"{d.request_id:<12} admitted={d.admitted!s:<5} paid {d.total_payment:6.3f} reason={d.rejection_reason}")
    print(f"budget rejections: {res.rejected_tenant_budget}")


if __name__ == "__main__":
    main()
