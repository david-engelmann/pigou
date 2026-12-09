"""Test suite for pigou EIP-1559 shadow pricing, Naor queue tolls, and Kelly fairness."""

from __future__ import annotations

import math
import pickle

import pytest

import pigou


def test_eip1559_target_stationarity_and_kantor_bridge() -> None:
    dims = [
        pigou.ResourceDimension(
            "input_tpm",
            capacity=100_000.0,
            target_utilization=0.80,
            min_price=1e-6,
            max_price=10.0,
            step_size=0.125,
            initial_price=0.002,
        ),
        pigou.ResourceDimension(
            "kv_blocks",
            capacity=512.0,
            target_utilization=0.75,
            min_price=1e-4,
            max_price=50.0,
            step_size=0.125,
            initial_price=0.10,
        ),
    ]
    ctrl = pigou.CongestionController(dims, base_token_price=0.0005)
    assert ctrl.epoch == 0

    # Stationary load: 80,000 TPM and 384 KV blocks
    q1 = ctrl.observe_epoch({"input_tpm": 80_000.0, "kv_blocks": 384.0})
    assert math.isclose(q1.resource_prices["input_tpm"], 0.002, rel_tol=0.0, abs_tol=1e-15)
    assert math.isclose(q1.resource_prices["kv_blocks"], 0.10, rel_tol=0.0, abs_tol=1e-15)
    assert q1.overloaded_resources == []

    # Overload TPM to 100,000 -> exp(0.125 * 0.25)
    q2 = ctrl.observe_epoch({"input_tpm": 100_000.0, "kv_blocks": 384.0})
    assert math.isclose(
        q2.resource_prices["input_tpm"],
        0.002 * math.exp(0.125 * 0.25),
        rel_tol=0.0,
        abs_tol=1e-15,
    )
    assert q2.overloaded_resources == ["input_tpm"]

    # Weighted kantor shadow price
    lam = ctrl.kantor_shadow_price({"input_tpm": 1.0, "kv_blocks": 1.0 / 256.0})
    expected = 0.0005 + q2.resource_prices["input_tpm"] + q2.resource_prices["kv_blocks"] / 256.0
    assert math.isclose(lam, expected, rel_tol=0.0, abs_tol=1e-15)


def test_clear_epoch_sheds_below_fee_and_enforces_hard_cap() -> None:
    dim = pigou.ResourceDimension(
        "slots", capacity=2.0, target_utilization=0.50, initial_price=5.0
    )
    ctrl = pigou.CongestionController([dim])

    reqs = [
        pigou.AdmissionRequest("spam", value=3.0, demands={"slots": 1.0}, priority_tip=0.0),
        pigou.AdmissionRequest("low_tip", value=20.0, demands={"slots": 1.0}, priority_tip=1.0),
        pigou.AdmissionRequest("high_tip", value=20.0, demands={"slots": 1.0}, priority_tip=4.0),
        pigou.AdmissionRequest("mid_tip", value=20.0, demands={"slots": 1.0}, priority_tip=2.5),
    ]
    res = ctrl.clear_epoch(reqs, enforce_hard_caps=True)
    assert res.rejected_below_fee == 1
    assert res.rejected_capacity == 1
    assert set(res.admitted_ids) == {"high_tip", "mid_tip"}
    assert res.admitted_usage["slots"] == 2.0

    by_id = {d.request_id: d for d in res.decisions}
    assert by_id["spam"].rejection_reason == "below_base_fee"
    assert by_id["low_tip"].rejection_reason == "capacity_exhausted"
    assert by_id["high_tip"].admitted and math.isclose(by_id["high_tip"].total_payment, 9.0)
    # Admitted usage (2.0) exceeded target load (1.0), so next shadow price rose!
    assert res.next_quote.resource_prices["slots"] > 5.0


def test_naor_queue_toll_incentive_compatibility() -> None:
    sched = pigou.naor_toll(
        arrival_rate=12.0, service_rate=10.0, service_reward=15.0, waiting_cost=10.0
    )
    assert sched.selfish_threshold == 15
    assert 0 < sched.optimal_threshold < sched.selfish_threshold
    assert sched.social_welfare_optimal > sched.social_welfare_selfish
    assert sched.deadweight_loss_recovered > 0.0

    # Verify toll implements n_soc: joining at n = n_soc - 1 is non-negative, joining at n = n_soc is negative
    step_cost = 10.0 / 10.0
    join_at_opt_minus_1 = 15.0 - sched.optimal_threshold * step_cost - sched.optimal_toll
    join_at_opt = 15.0 - (sched.optimal_threshold + 1) * step_cost - sched.optimal_toll
    assert join_at_opt_minus_1 >= 0.0
    assert join_at_opt < 0.0


def test_kelly_proportional_fairness_and_bounds() -> None:
    unbounded = pigou.kelly_allocate([1.0, 2.0, 7.0], capacity=1_000.0)
    assert math.isclose(unbounded.rates[0], 100.0, rel_tol=1e-9)
    assert math.isclose(unbounded.rates[1], 200.0, rel_tol=1e-9)
    assert math.isclose(unbounded.rates[2], 700.0, rel_tol=1e-9)

    bounded = pigou.kelly_allocate(
        [10.0, 30.0, 60.0],
        capacity=100.0,
        min_rates=[20.0, 5.0, 5.0],
        max_rates=[50.0, 50.0, 40.0],
    )
    assert math.isclose(bounded.total_allocated, 100.0, rel_tol=1e-9)
    assert math.isclose(bounded.rates[0], 20.0, abs_tol=1e-6)
    assert math.isclose(bounded.rates[1], 40.0, abs_tol=1e-6)
    assert math.isclose(bounded.rates[2], 40.0, abs_tol=1e-6)


def test_pickle_and_binary_snapshot_roundtrip() -> None:
    dim = pigou.ResourceDimension("tpm", capacity=50_000.0, initial_price=0.005)
    ctrl = pigou.CongestionController([dim], base_token_price=0.0002)
    ctrl.observe_epoch({"tpm": 48_000.0})

    restored = pickle.loads(pickle.dumps(ctrl))
    assert restored.epoch == ctrl.epoch
    assert restored.quote().resource_prices == ctrl.quote().resource_prices

    with pytest.raises(ValueError, match="corrupted"):
        pigou.CongestionController.from_bytes(b"BAD!")


def test_validation_rejects_nan_inf_and_invalid_bounds() -> None:
    with pytest.raises(ValueError):
        pigou.ResourceDimension("", capacity=100.0)
    with pytest.raises(ValueError):
        pigou.ResourceDimension("tpm", capacity=float("nan"))
    with pytest.raises(ValueError):
        pigou.ResourceDimension("tpm", capacity=100.0, target_utilization=1.0)
    with pytest.raises(ValueError):
        pigou.naor_toll(0.0, 10.0, 5.0, 1.0)
    with pytest.raises(ValueError):
        pigou.kelly_allocate([1.0, -2.0], capacity=100.0)
    with pytest.raises(ValueError):
        pigou.kelly_allocate([1.0, 1.0], capacity=10.0, min_rates=[6.0, 6.0])


def test_naor_welfare_flat_region_consistency() -> None:
    s = pigou.naor_toll(
        arrival_rate=6.423458926594728,
        service_rate=9.378941145484799,
        service_reward=35.73783522180961,
        waiting_cost=0.9910577094763143,
    )
    assert s.selfish_threshold == 338
    assert s.optimal_threshold <= s.selfish_threshold
    assert s.social_welfare_optimal >= s.social_welfare_selfish - 1e-6
    assert s.toll_low <= s.optimal_toll <= s.toll_high


def test_naor_sharp_regime_threshold() -> None:
    # rho = 2 (overloaded): the social optimum is a small sharp cutoff.
    s = pigou.naor_toll(
        arrival_rate=8.0, service_rate=4.0, service_reward=10.0, waiting_cost=1.0
    )
    assert s.selfish_threshold == 40

    def welfare(n: int) -> float:
        if n == 0:
            return 0.0
        rho = 2.0
        w = [rho**k for k in range(n + 1)]
        z = sum(w)
        return 10.0 * 8.0 * (1.0 - w[n] / z) - 1.0 * sum(
            k * x for k, x in enumerate(w)
        ) / z

    best = max(range(0, 60), key=welfare)
    assert s.optimal_threshold == best
    assert math.isclose(s.social_welfare_optimal, welfare(best), rel_tol=1e-9)


def test_kelly_closed_form_python() -> None:
    alloc = pigou.kelly_allocate([1.0, 2.0, 3.0, 4.0], capacity=20.0)
    for got, want in zip(alloc.rates, [2.0, 4.0, 6.0, 8.0]):
        assert math.isclose(got, want, abs_tol=1e-9)
    assert math.isclose(alloc.shadow_price, 0.5, abs_tol=1e-9)


def test_price_fixed_point_and_bounds_python() -> None:
    dim = pigou.ResourceDimension(
        "cpu", capacity=100.0, target_utilization=0.8,
        min_price=0.01, max_price=100.0, step_size=0.7, initial_price=1.0,
    )
    ctl = pigou.CongestionController([dim], base_token_price=0.0)
    for _ in range(5):
        q = ctl.observe_epoch({"cpu": 80.0})
        assert math.isclose(q.resource_prices["cpu"], 1.0, abs_tol=1e-12)
    q = ctl.observe_epoch({"cpu": 100.0})
    assert q.resource_prices["cpu"] > 1.0
    for _ in range(50):
        q = ctl.observe_epoch({"cpu": 100.0})
    assert q.resource_prices["cpu"] <= 100.0


def test_stability_classification_bounds_and_report() -> None:
    assert pigou.classify_step_size(0.125, 1.0) == "monotone"
    assert pigou.classify_step_size(1.5, 1.0) == "damped_oscillation"
    assert pigou.classify_step_size(1.0, 2.0) == "marginal_period_two"
    assert pigou.classify_step_size(2.0, 1.6) == "unstable"
    assert pigou.max_stable_step_size(2.0) == pytest.approx(1.0)
    assert pigou.max_monotone_step_size(2.0) == pytest.approx(0.5)
    with pytest.raises(ValueError):
        pigou.classify_step_size(0.125, 0.0)

    dims = [
        pigou.ResourceDimension(
            "tpm", capacity=1_000.0, target_utilization=0.8,
            min_price=1e-9, max_price=1e9, step_size=0.125,
        ),
        pigou.ResourceDimension(
            "slots", capacity=64.0, target_utilization=0.75,
            min_price=1e-9, max_price=1e9, step_size=1.0,
        ),
    ]
    ctrl = pigou.CongestionController(dims, base_token_price=0.0)
    report = ctrl.stability_report({"tpm": 1.0, "slots": 3.0})
    assert [r.classification for r in report] == ["monotone", "unstable"]
    assert report[1].gain == pytest.approx(3.0)
    with pytest.raises(ValueError):
        ctrl.stability_report({"tpm": 1.0})


def test_closed_loop_step_load_converges_within_bound_and_cycles_beyond_it() -> None:
    def run(step_size: float, elasticity: float, p0: float, epochs: int) -> list[float]:
        dim = pigou.ResourceDimension(
            "tpm", capacity=1_000.0, target_utilization=0.8,
            min_price=1e-9, max_price=1e9, step_size=step_size,
            initial_price=p0,
        )
        ctrl = pigou.CongestionController([dim], base_token_price=0.0)
        ys = []
        for _ in range(epochs):
            price = ctrl.quote().resource_prices["tpm"]
            ctrl.observe_epoch({"tpm": 800.0 * price ** (-elasticity)})
            ys.append(math.log(ctrl.quote().resource_prices["tpm"]))
        return ys

    stable = run(0.125, 1.0, 0.05, 300)
    assert abs(stable[-1]) < 1e-6
    assert all(y <= 1e-12 for y in stable)

    unstable = run(2.0, 1.6, 0.125, 400)
    tail_steps = [abs(b - a) for a, b in zip(unstable[300:], unstable[301:])]
    assert max(tail_steps) > 0.05


def test_tenant_budget_caps_and_snapshot_roundtrip() -> None:
    dim = pigou.ResourceDimension(
        "tpm", capacity=100_000.0, target_utilization=0.8,
        min_price=1e-6, max_price=100.0, step_size=0.125,
        initial_price=0.001,
    )
    ctrl = pigou.CongestionController([dim], base_token_price=0.0)
    ctrl.set_tenant_budget("alpha", 10.0)
    assert ctrl.tenant_budgets() == {"alpha": 10.0}

    def req(rid: str, tenant: str | None) -> pigou.AdmissionRequest:
        return pigou.AdmissionRequest(
            rid, value=25.0, demands={"tpm": 4_000.0},
            priority_tip=2.0, tenant_id=tenant,
        )

    out = ctrl.clear_epoch(
        [req("a1", "alpha"), req("a2", "alpha"), req("b1", "beta"), req("u1", None)],
        enforce_hard_caps=True,
    )
    assert out.admitted_ids == ["a1", "b1", "u1"]
    assert out.rejected_tenant_budget == 1
    a2 = next(d for d in out.decisions if d.request_id == "a2")
    assert a2.rejection_reason == "tenant_budget_exhausted"

    restored = pigou.CongestionController.from_bytes(ctrl.to_bytes())
    assert restored.tenant_budget("alpha") == pytest.approx(10.0)
    assert ctrl.remove_tenant_budget("alpha") == pytest.approx(10.0)
    assert ctrl.tenant_budget("alpha") is None

def test_version() -> None:
    import pigou
    assert isinstance(pigou.__version__, str)
    assert pigou.__version__ == "0.4.2"
