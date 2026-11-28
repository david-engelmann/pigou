"""Minimal quickstart for pigou congestion tolls, EIP-1559 shadow prices, and Naor admission."""

from __future__ import annotations

import pigou


def main() -> None:
    dims = [
        pigou.ResourceDimension(
            "input_tpm",
            capacity=100_000.0,
            target_utilization=0.80,
            initial_price=0.0008,
        ),
        pigou.ResourceDimension(
            "kv_blocks",
            capacity=512.0,
            target_utilization=0.75,
            initial_price=0.04,
        ),
    ]
    ctrl = pigou.CongestionController(dims, base_token_price=0.0002)

    requests = [
        pigou.AdmissionRequest(
            "interactive_fix",
            value=32.0,
            demands={"input_tpm": 6_000.0, "kv_blocks": 12.0},
            priority_tip=3.0,
        ),
        pigou.AdmissionRequest(
            "speculative_retry",
            value=1.2,
            demands={"input_tpm": 8_000.0, "kv_blocks": 24.0},
        ),
    ]
    res = ctrl.clear_epoch(requests, enforce_hard_caps=True)
    lambda_t = ctrl.kantor_shadow_price({"input_tpm": 1.0, "kv_blocks": 1.0 / 256.0})
    print(f"Admitted: {res.admitted_ids} | kantor lambda_t: {lambda_t:.6f}")

    sched = pigou.naor_toll(
        arrival_rate=9.5, service_rate=10.0, service_reward=12.0, waiting_cost=1.5
    )
    print(
        f"Naor M/M/1: n_soc={sched.optimal_threshold} vs n_self={sched.selfish_threshold}, "
        f"toll*={sched.optimal_toll:.3f}"
    )

    alloc = pigou.kelly_allocate([10.0, 30.0, 60.0], capacity=100_000.0)
    print(f"Kelly TPM shares: {[round(r, 1) for r in alloc.rates]}")


if __name__ == "__main__":
    main()
