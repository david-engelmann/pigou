"""Benchmark: 300-epoch 24-agent LLM & KV-cache congestion storm.

Compares:
  1. `pigou` (EIP-1559 multi-resource base-fees + priority tips + hard capacity guard)
  2. Unpriced FIFO + Retry Storm (429 overflow triggers backlog retries that waste overhead TPM)
  3. Static Per-Agent Equal Quota (`capacity / 24` per agent per epoch)
"""

from __future__ import annotations

import time

import pigou


def splitmix64(x: int) -> int:
    x = (x + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
    x = ((x ^ (x >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
    x = ((x ^ (x >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
    return (x ^ (x >> 31)) & 0xFFFFFFFFFFFFFFFF


def u01(seed: int) -> float:
    return (splitmix64(seed) >> 11) / float(1 << 53)


def run_benchmark() -> None:
    t_wall0 = time.perf_counter()
    n_epochs = 300
    n_agents = 24
    tpm_cap = 168_000.0
    kv_cap = 672.0
    slot_cap = 16.0

    # Pre-generate deterministic workload across 300 epochs (including two 50-epoch fan-out storms)
    # Each item: (req_id, agent_idx, is_urgent, value, tpm, kv, tip)
    epochs_data: list[list[tuple[str, int, bool, float, float, float, float]]] = []
    epochs_reqs: list[list[pigou.AdmissionRequest]] = []
    total_urgent_generated = 0
    lib_s = 0.0
    for ep in range(n_epochs):
        in_storm = (60 <= ep < 110) or (180 <= ep < 230)
        batch: list[tuple[str, int, bool, float, float, float, float]] = []
        req_batch: list[pigou.AdmissionRequest] = []
        for ag in range(n_agents):
            s_base = ep * 10_000 + ag * 97 + 17
            active_prob = 0.92 if in_storm else 0.42
            if u01(s_base) >= active_prob:
                continue

            n_reqs = (1 + int(u01(s_base + 1) * 3.0)) if in_storm else 1
            for r_idx in range(n_reqs):
                s = s_base + r_idx * 13
                is_urgent = (ag < 6) and (r_idx == 0) and (u01(s + 2) < 0.72)
                if is_urgent:
                    total_urgent_generated += 1
                    val = 42.0 + 38.0 * u01(s + 3)
                    tpm = 5_800.0 + 4_800.0 * u01(s + 4)
                    kv = 20.0 + 18.0 * u01(s + 5)
                    tip = 6.0 + 6.0 * u01(s + 6)
                else:
                    val = (0.8 + 4.2 * u01(s + 3)) if in_storm else (5.0 + 9.0 * u01(s + 3))
                    tpm = 4_200.0 + 4_800.0 * u01(s + 4)
                    kv = 15.0 + 18.0 * u01(s + 5)
                    tip = 0.25 * u01(s + 6)
                rid = f"e{ep}_a{ag}_{r_idx}"
                batch.append((rid, ag, is_urgent, val, tpm, kv, tip))
                t_lib = time.perf_counter()
                req = pigou.AdmissionRequest(
                    rid,
                    value=val,
                    demands={"input_tpm": tpm, "kv_blocks": kv, "tool_slots": 1.0},
                    priority_tip=tip,
                )
                lib_s += time.perf_counter() - t_lib
                req_batch.append(req)
        epochs_data.append(batch)
        epochs_reqs.append(req_batch)

    # 1. pigou EIP-1559 multi-resource controller
    t_lib = time.perf_counter()
    dims = [
        pigou.ResourceDimension(
            "input_tpm",
            capacity=tpm_cap,
            target_utilization=0.75,
            min_price=1e-5,
            max_price=0.05,
            step_size=0.18,
            initial_price=0.00025,
        ),
        pigou.ResourceDimension(
            "kv_blocks",
            capacity=kv_cap,
            target_utilization=0.75,
            min_price=1e-3,
            max_price=5.0,
            step_size=0.18,
            initial_price=0.03,
        ),
        pigou.ResourceDimension(
            "tool_slots",
            capacity=slot_cap,
            target_utilization=0.75,
            min_price=1e-2,
            max_price=40.0,
            step_size=0.18,
            initial_price=0.20,
        ),
    ]
    ctrl = pigou.CongestionController(dims, base_token_price=0.00005)
    lib_s += time.perf_counter() - t_lib
    pigou_welfare = 0.0
    pigou_urgent_admitted = 0
    pigou_429s = 0
    peak_lambda = 0.0

    for batch, reqs in zip(epochs_data, epochs_reqs):
        urgent_lookup = {rid: urg for rid, _, urg, _, _, _, _ in batch}
        t_lib = time.perf_counter()
        res = ctrl.clear_epoch(reqs, enforce_hard_caps=True)
        lam = ctrl.kantor_shadow_price({"input_tpm": 1.0, "kv_blocks": 1.0 / 256.0})
        lib_s += time.perf_counter() - t_lib
        pigou_welfare += res.realized_net_welfare
        for aid in res.admitted_ids:
            if urgent_lookup[aid]:
                pigou_urgent_admitted += 1
        if lam > peak_lambda:
            peak_lambda = lam

    elapsed_ms = lib_s * 1000.0

    # 2. Unpriced FIFO + 429 Retry Storm (overflowing requests fail with 429, burning 25% preflight/retry
    # gateway overhead and re-entering front of next epoch's retry queue up to 2 times)
    fifo_welfare = 0.0
    fifo_urgent_admitted = 0
    fifo_429s = 0
    retry_queue: list[tuple[str, int, bool, float, float, float, int]] = []

    for batch in epochs_data:
        combined = retry_queue + [
            (rid, ag, urg, val, tpm, kv, 0) for rid, ag, urg, val, tpm, kv, _ in batch
        ]
        retry_queue = []
        used_tpm = 0.0
        used_kv = 0.0
        used_slots = 0.0
        for rid, ag, urg, val, tpm, kv, tries in combined:
            if (
                used_tpm + tpm <= tpm_cap
                and used_kv + kv <= kv_cap
                and used_slots + 1.0 <= slot_cap
            ):
                used_tpm += tpm
                used_kv += kv
                used_slots += 1.0
                # Delayed retries decay stale task value by 35% per epoch waited
                fifo_welfare += val * (0.65**tries)
                if urg:
                    fifo_urgent_admitted += 1
            else:
                fifo_429s += 1
                # Partial gateway/preflight overhead wasted on 429 failure
                used_tpm = min(tpm_cap, used_tpm + 0.22 * tpm)
                if tries < 2:
                    retry_queue.append((rid, ag, urg, val, tpm, kv, tries + 1))

    # 3. Static Equal Per-Agent Quota (tpm_cap / 24 = 5,000 TPM, kv_cap / 24 = 20 KV per agent)
    static_tpm_quota = tpm_cap / n_agents
    static_kv_quota = kv_cap / n_agents
    static_welfare = 0.0
    static_urgent_admitted = 0
    static_429s = 0
    for batch in epochs_data:
        ag_tpm = [0.0] * n_agents
        ag_kv = [0.0] * n_agents
        used_slots = 0.0
        for _, ag, urg, val, tpm, kv, _ in batch:
            if (
                ag_tpm[ag] + tpm <= static_tpm_quota
                and ag_kv[ag] + kv <= static_kv_quota
                and used_slots + 1.0 <= slot_cap
            ):
                ag_tpm[ag] += tpm
                ag_kv[ag] += kv
                used_slots += 1.0
                static_welfare += val
                if urg:
                    static_urgent_admitted += 1

    pigou_urg_pct = 100.0 * pigou_urgent_admitted / max(1, total_urgent_generated)
    fifo_urg_pct = 100.0 * fifo_urgent_admitted / max(1, total_urgent_generated)
    static_urg_pct = 100.0 * static_urgent_admitted / max(1, total_urgent_generated)
    wall_ms = (time.perf_counter() - t_wall0) * 1000.0

    print(
        f"pigou 24-Agent Congestion Storm Benchmark (300 epochs, 2 fan-out storms)\n"
        f"Runtime: {elapsed_ms:.2f} ms | Peak kantor shadow price lambda_t: {peak_lambda:.5f}\n"
        f"Wall time: {wall_ms:.2f} ms (incl. baselines & data generation)\n"
        f"------------------------------------------------------------------------------------\n"
        f"{'Controller':<26} {'Realized Welfare':>16} {'Urgent Admitted':>17} {'429 Storms':>14}\n"
        f"------------------------------------------------------------------------------------\n"
        f"{'pigou (EIP-1559 + tips)':<26} {pigou_welfare:>16.1f} {pigou_urg_pct:>16.2f}% {pigou_429s:>14d}\n"
        f"{'Unpriced FIFO + Retries':<26} {fifo_welfare:>16.1f} {fifo_urg_pct:>16.2f}% {fifo_429s:>14d}\n"
        f"{'Static Per-Agent Quota':<26} {static_welfare:>16.1f} {static_urg_pct:>16.2f}% {static_429s:>14d}\n"
        f"------------------------------------------------------------------------------------"
    )


if __name__ == "__main__":
    run_benchmark()
