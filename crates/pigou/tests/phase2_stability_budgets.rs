//! Phase 2 oracles: step-size stability bounds proven against the actual
//! closed loop (isoelastic demand driving `observe_epoch`), and per-tenant
//! budget caps enforced at epoch clearing.

use std::collections::BTreeMap;

use pigou::{
    classify_step_size, max_monotone_step_size, max_stable_step_size, AdmissionRequest,
    CongestionController, PigouError, RejectionReason, ResourceDimension, StepStability,
};

fn one_dim(step_size: f64, initial_price: f64) -> CongestionController {
    let dim = ResourceDimension::new(
        "tpm",
        1_000.0,
        0.80,
        1e-9,
        1e9,
        step_size,
        Some(initial_price),
    )
    .unwrap();
    CongestionController::new(vec![dim], 0.0).unwrap()
}

/// Drive the closed loop: isoelastic demand `u(p) = T * (p / p*)^-eps`
/// with equilibrium price `p* = 1` and target load `T = 800`. A step load
/// is applied at epoch 0 by starting the price away from `p*`. Returns
/// the log-price displacement `y_t = ln(p_t / p*)` after each epoch.
fn closed_loop(step_size: f64, elasticity: f64, p0: f64, epochs: usize) -> Vec<f64> {
    let mut ctrl = one_dim(step_size, p0);
    let target = 800.0_f64;
    let mut ys = Vec::with_capacity(epochs);
    for _ in 0..epochs {
        let price = ctrl.quote().resource_prices["tpm"];
        let usage = target * price.powf(-elasticity);
        ctrl.observe_epoch(&BTreeMap::from([("tpm".into(), usage)]))
            .unwrap();
        let new_price = ctrl.quote().resource_prices["tpm"];
        ys.push(new_price.ln());
    }
    ys
}

#[test]
fn classifier_boundaries_and_bounds() {
    assert_eq!(
        classify_step_size(0.125, 1.0).unwrap(),
        StepStability::Monotone
    );
    // Gain exactly 1: deadbeat boundary, still monotone class.
    assert_eq!(
        classify_step_size(0.5, 2.0).unwrap(),
        StepStability::Monotone
    );
    assert_eq!(
        classify_step_size(1.5, 1.0).unwrap(),
        StepStability::DampedOscillation
    );
    // Gain exactly 2: period-2 marginal.
    assert_eq!(
        classify_step_size(1.0, 2.0).unwrap(),
        StepStability::MarginalPeriodTwo
    );
    assert_eq!(
        classify_step_size(2.0, 1.6).unwrap(),
        StepStability::Unstable
    );

    assert_eq!(max_stable_step_size(2.0).unwrap(), 1.0);
    assert_eq!(max_monotone_step_size(2.0).unwrap(), 0.5);
    assert_eq!(max_stable_step_size(0.5).unwrap(), 4.0);

    assert!(matches!(
        classify_step_size(0.125, 0.0),
        Err(PigouError::InvalidElasticityValue(_))
    ));
    // A subnormal elasticity would make the bound infinite: refused.
    assert!(matches!(
        max_stable_step_size(f64::from_bits(1)),
        Err(PigouError::InvalidElasticityValue(_))
    ));
    assert!(matches!(
        max_stable_step_size(f64::NAN),
        Err(PigouError::InvalidElasticityValue(_))
    ));
    assert!(classify_step_size(0.0, 1.0).is_err());
}

#[test]
fn closed_loop_monotone_regime_converges_without_overshoot() {
    // Production default shape: s = 0.125, unit elasticity, gain 0.125.
    let ys = closed_loop(0.125, 1.0, 0.05, 300);
    // Approaches from below and never crosses the fixed point.
    assert!(
        ys.iter().all(|&y| y <= 1e-12),
        "overshoot in monotone regime"
    );
    // Converged: displacement and per-epoch movement both vanish.
    assert!(ys[299].abs() < 1e-6, "final displacement {}", ys[299]);
    let tail_step = (ys[299] - ys[298]).abs();
    assert!(tail_step < 1e-9, "tail step {tail_step}");
}

#[test]
fn closed_loop_damped_oscillation_decays_to_fixed_point() {
    // Gain 1.5: sign-alternating overshoot with a decaying envelope.
    let ys = closed_loop(1.5, 1.0, 0.05, 300);
    let early_amp = ys[20..70].iter().fold(0.0_f64, |a, &y| a.max(y.abs()));
    let late_amp = ys[150..200].iter().fold(0.0_f64, |a, &y| a.max(y.abs()));
    assert!(
        late_amp < 0.5 * early_amp,
        "envelope not decaying: early {early_amp}, late {late_amp}"
    );
    assert!(ys[299].abs() < 1e-3, "final displacement {}", ys[299]);
    // It really oscillated on the way in (sign changes happened).
    let signs = ys[..100].windows(2).filter(|w| w[0] * w[1] < 0.0).count();
    assert!(signs >= 3, "expected oscillation, saw {signs} sign changes");
}

#[test]
fn closed_loop_unstable_regime_limit_cycles() {
    // Gain 3.2 > 2: the fixed point repels; the loop must NOT converge.
    // This is the falsifiability leg of the stability bound.
    let ys = closed_loop(2.0, 1.6, 0.125, 400);
    let tail = &ys[300..400];
    let max_step = tail
        .windows(2)
        .fold(0.0_f64, |a, w| a.max((w[1] - w[0]).abs()));
    let max_disp = tail.iter().fold(0.0_f64, |a, &y| a.max(y.abs()));
    assert!(
        max_step > 0.05,
        "unstable loop settled: max tail step {max_step}"
    );
    assert!(
        max_disp > 0.5,
        "unstable loop hugged the fixed point: max tail displacement {max_disp}"
    );
    assert_eq!(
        classify_step_size(2.0, 1.6).unwrap(),
        StepStability::Unstable
    );
}

#[test]
fn stability_report_covers_every_dimension() {
    let dims = vec![
        ResourceDimension::new("tpm", 1_000.0, 0.8, 1e-9, 1e9, 0.125, None).unwrap(),
        ResourceDimension::new("slots", 64.0, 0.75, 1e-9, 1e9, 1.0, None).unwrap(),
    ];
    let ctrl = CongestionController::new(dims, 0.0).unwrap();
    let report = ctrl
        .stability_report(&BTreeMap::from([
            ("tpm".into(), 1.0),
            ("slots".into(), 3.0),
        ]))
        .unwrap();
    assert_eq!(report.len(), 2);
    assert_eq!(report[0].resource_id, "tpm");
    assert_eq!(report[0].classification, StepStability::Monotone);
    assert_eq!(report[1].resource_id, "slots");
    assert_eq!(report[1].gain, 3.0);
    assert_eq!(report[1].classification, StepStability::Unstable);
    assert!((report[1].max_stable_step_size - 2.0 / 3.0).abs() < 1e-15);

    // Missing elasticity is an error, never a silent omission.
    assert!(matches!(
        ctrl.stability_report(&BTreeMap::from([("tpm".into(), 1.0)])),
        Err(PigouError::MissingElasticity(_))
    ));
    // Unknown id is an error.
    assert!(matches!(
        ctrl.stability_report(&BTreeMap::from([
            ("tpm".into(), 1.0),
            ("slots".into(), 1.0),
            ("gpu".into(), 1.0),
        ])),
        Err(PigouError::UnknownResourceId(_))
    ));
    // Invalid elasticity value is an error.
    assert!(matches!(
        ctrl.stability_report(&BTreeMap::from([
            ("tpm".into(), -1.0),
            ("slots".into(), 1.0),
        ])),
        Err(PigouError::InvalidElasticityValue(_))
    ));
}

fn tpm_controller() -> CongestionController {
    let dim =
        ResourceDimension::new("tpm", 100_000.0, 0.80, 1e-6, 100.0, 0.125, Some(0.001)).unwrap();
    CongestionController::new(vec![dim], 0.0).unwrap()
}

fn tenant_req(id: &str, tenant: &str) -> AdmissionRequest {
    // Toll = 4_000 * 0.001 = 4.0; tip 2.0 fully payable (surplus 21).
    AdmissionRequest::with_tenant(
        id,
        tenant,
        25.0,
        BTreeMap::from([("tpm".into(), 4_000.0)]),
        2.0,
    )
    .unwrap()
}

#[test]
fn tenant_budget_caps_epoch_spend_per_tenant() {
    let mut ctrl = tpm_controller();
    ctrl.set_tenant_budget("alpha", 10.0).unwrap();
    let reqs = vec![
        tenant_req("a1", "alpha"),
        tenant_req("a2", "alpha"),
        tenant_req("b1", "beta"),
        AdmissionRequest::new("u1", 25.0, BTreeMap::from([("tpm".into(), 4_000.0)]), 2.0).unwrap(),
    ];
    let out = ctrl.clear_epoch(&reqs, true).unwrap();
    // a1 pays 6.0 (toll 4 + tip 2); a2 would take alpha to 12 > cap 10.
    assert_eq!(out.admitted_ids, vec!["a1", "b1", "u1"]);
    assert_eq!(out.rejected_tenant_budget, 1);
    let a2 = out.decisions.iter().find(|d| d.request_id == "a2").unwrap();
    assert!(!a2.admitted);
    assert_eq!(
        a2.rejection_reason,
        Some(RejectionReason::TenantBudgetExhausted)
    );
    assert_eq!(
        a2.rejection_reason.unwrap().as_str(),
        "tenant_budget_exhausted"
    );
}

#[test]
fn tenant_budget_exact_cap_admits_and_spend_resets_next_epoch() {
    let mut ctrl = tpm_controller();
    ctrl.set_tenant_budget("alpha", 12.0).unwrap();
    let out = ctrl
        .clear_epoch(
            &[tenant_req("a1", "alpha"), tenant_req("a2", "alpha")],
            true,
        )
        .unwrap();
    // 6 + 6 = 12 exactly meets the cap.
    assert_eq!(out.admitted_ids.len(), 2);
    assert_eq!(out.rejected_tenant_budget, 0);
    // The cap is per-epoch: the next epoch admits again.
    let out2 = ctrl
        .clear_epoch(&[tenant_req("a3", "alpha")], true)
        .unwrap();
    assert_eq!(out2.admitted_ids, vec!["a3"]);
}

#[test]
fn budget_rejection_consumes_no_capacity() {
    // Capacity fits exactly two 4,000-unit requests. The capped tenant's
    // request is considered first (highest tip density) and is
    // budget-rejected; both later requests must still be admitted,
    // proving the rejection consumed no capacity.
    let dim =
        ResourceDimension::new("tpm", 8_000.0, 0.80, 1e-6, 100.0, 0.125, Some(0.001)).unwrap();
    let mut ctrl = CongestionController::new(vec![dim], 0.0).unwrap();
    ctrl.set_tenant_budget("capped", 0.0).unwrap();
    let capped = AdmissionRequest::with_tenant(
        "r1",
        "capped",
        100.0,
        BTreeMap::from([("tpm".into(), 4_000.0)]),
        10.0,
    )
    .unwrap();
    let plain = |id: &str| {
        AdmissionRequest::new(id, 100.0, BTreeMap::from([("tpm".into(), 4_000.0)]), 0.0).unwrap()
    };
    let out = ctrl
        .clear_epoch(&[capped, plain("r2"), plain("r3")], true)
        .unwrap();
    assert_eq!(out.admitted_ids, vec!["r2", "r3"]);
    assert_eq!(out.rejected_tenant_budget, 1);
    assert_eq!(out.rejected_capacity, 0);
    assert_eq!(out.admitted_usage["tpm"], 8_000.0);
}

#[test]
fn tenant_budget_zero_cap_and_validation() {
    let mut ctrl = tpm_controller();
    ctrl.set_tenant_budget("frozen", 0.0).unwrap();
    let out = ctrl
        .clear_epoch(&[tenant_req("f1", "frozen")], true)
        .unwrap();
    assert_eq!(out.rejected_tenant_budget, 1);
    assert!(out.admitted_ids.is_empty());

    assert!(matches!(
        ctrl.set_tenant_budget("  ", 5.0),
        Err(PigouError::EmptyTenantId)
    ));
    // Symmetric: an explicitly blank tenant on a request is refused too
    // (the empty-string sentinel is reserved for untenanted requests).
    assert!(matches!(
        AdmissionRequest::with_tenant(
            "x",
            "  ",
            25.0,
            BTreeMap::from([("tpm".into(), 4_000.0)]),
            2.0,
        ),
        Err(PigouError::EmptyTenantId)
    ));
    assert!(matches!(
        ctrl.set_tenant_budget("alpha", -1.0),
        Err(PigouError::InvalidTenantBudget { .. })
    ));
    assert_eq!(ctrl.tenant_budget("frozen"), Some(0.0));
    assert_eq!(ctrl.remove_tenant_budget("frozen"), Some(0.0));
    assert_eq!(ctrl.tenant_budget("frozen"), None);
}

#[test]
fn tenant_budgets_snapshot_roundtrip_and_legacy_compat() {
    let mut ctrl = tpm_controller();
    ctrl.set_tenant_budget("alpha", 10.0).unwrap();
    ctrl.set_tenant_budget("beta", 250.5).unwrap();
    let restored = CongestionController::from_bytes(&ctrl.to_bytes()).unwrap();
    assert_eq!(ctrl, restored);
    assert_eq!(restored.tenant_budget("beta"), Some(250.5));

    // Legacy snapshot: a budgetless controller's bytes minus the trailing
    // zero-count section load fine and carry no caps.
    let legacy_ctrl = tpm_controller();
    let mut bytes = legacy_ctrl.to_bytes();
    bytes.truncate(bytes.len() - 8);
    let restored_legacy = CongestionController::from_bytes(&bytes).unwrap();
    assert!(restored_legacy.tenant_budgets().is_empty());
    assert_eq!(restored_legacy.epoch(), legacy_ctrl.epoch());

    // A snapshot carrying the same tenant twice is corrupt (dimensions
    // reject duplicates too; the budget section is just as strict).
    let mut dup = legacy_ctrl.to_bytes();
    dup.truncate(dup.len() - 8);
    dup.extend_from_slice(&2u64.to_le_bytes());
    for _ in 0..2 {
        dup.extend_from_slice(&5u64.to_le_bytes());
        dup.extend_from_slice(b"alpha");
        dup.extend_from_slice(&1.0f64.to_le_bytes());
    }
    assert!(CongestionController::from_bytes(&dup).is_err());
}
