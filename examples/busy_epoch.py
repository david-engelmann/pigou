"""One overloaded epoch: who gets in, why the rest do not, and what it cost.

Six requests compete for 64 KV cache blocks and 40,000 input tokens per
minute. Their combined demand is well above capacity. `clear_epoch` charges
each request a base toll at the current prices, rejects any request worth
less than its toll, ranks the rest by tip per unit of capacity, and admits
them in that order until capacity runs out. The script prints every
decision, the epoch's accounting and the prices quoted for the next epoch.
"""

from __future__ import annotations

import pigou


def main() -> None:
    ctrl = pigou.CongestionController(
        [
            pigou.ResourceDimension("input_tpm", capacity=40_000.0, target_utilization=0.8, initial_price=0.0004),
            pigou.ResourceDimension("kv_blocks", capacity=64.0, target_utilization=0.75, initial_price=0.05),
        ]
    )
    requests = [
        pigou.AdmissionRequest("hotfix", value=40.0, demands={"input_tpm": 9_000.0, "kv_blocks": 16.0}, priority_tip=4.0),
        pigou.AdmissionRequest("chat_turn", value=12.0, demands={"input_tpm": 3_000.0, "kv_blocks": 8.0}, priority_tip=1.0),
        pigou.AdmissionRequest("batch_eval", value=20.0, demands={"input_tpm": 16_000.0, "kv_blocks": 24.0}, priority_tip=0.5),
        pigou.AdmissionRequest("summary", value=8.0, demands={"input_tpm": 6_000.0, "kv_blocks": 12.0}, priority_tip=0.8),
        pigou.AdmissionRequest("long_context", value=30.0, demands={"input_tpm": 14_000.0, "kv_blocks": 28.0}, priority_tip=2.0),
        pigou.AdmissionRequest("retry", value=1.5, demands={"input_tpm": 5_000.0, "kv_blocks": 10.0}),
    ]
    res = ctrl.clear_epoch(requests, enforce_hard_caps=True)
    for d in res.decisions:
        print(
            f"{d.request_id:<13} admitted={d.admitted!s:<5} toll {d.base_toll:6.3f}  tip {d.effective_tip:5.3f}  "
            f"paid {d.total_payment:6.3f}  surplus {d.net_surplus:6.3f}  reason={d.rejection_reason}"
        )
    print(f"admitted: {res.admitted_ids}")
    print(f"rejected below fee: {res.rejected_below_fee}, out of capacity: {res.rejected_capacity}")
    print("admitted usage:", {k: round(v, 1) for k, v in res.admitted_usage.items()})
    print(
        f"tolls burned {res.total_base_tolls_burned:.3f}  tips paid {res.total_tips_paid:.3f}  "
        f"realized net welfare {res.realized_net_welfare:.3f}"
    )
    q = res.next_quote
    print(f"next epoch {q.epoch}: prices", {k: round(v, 6) for k, v in q.resource_prices.items()})
    print("utilization", {k: round(v, 4) for k, v in q.utilizations.items()}, "overloaded", q.overloaded_resources)


if __name__ == "__main__":
    main()
