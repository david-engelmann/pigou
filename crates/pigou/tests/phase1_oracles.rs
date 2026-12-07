//! Phase 1 correctness hardening (brief §5, gates G1–G4) for `pigou`.
//!
//! Oracles: the Naor M/M/1 toll schedule against a brute-force
//! stationary-distribution welfare computation (pi_k proportional to
//! rho^k, summed directly), Kelly proportional-fairness allocations
//! against their KKT conditions, the congestion controller's price
//! bounds invariant under randomized epoch loads, and a
//! 10,000-mutation `from_bytes` fuzz that must never panic.

use pigou::{kelly_allocate, naor_toll, CongestionController, ResourceDimension};
use std::collections::BTreeMap;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % (n as u64)) as usize
    }
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }
}

/// Textbook M/M/1/n welfare from the stationary distribution, summed
/// directly: pi_k = rho^k / sum_j rho^j, blocking = pi_n,
/// mean length = sum k pi_k, W = R * lambda * (1 - pi_n) - cw * L.
fn brute_welfare(lambda: f64, mu: f64, reward: f64, cw: f64, n: u64) -> f64 {
    if n == 0 {
        return 0.0;
    }
    let rho = lambda / mu;
    let weights: Vec<f64> = (0..=n).map(|k| rho.powi(k as i32)).collect();
    let z: f64 = weights.iter().sum();
    let p_block = weights[n as usize] / z;
    let mean_len: f64 = weights
        .iter()
        .enumerate()
        .map(|(k, w)| k as f64 * w / z)
        .sum();
    reward * lambda * (1.0 - p_block) - cw * mean_len
}

#[test]
fn naor_matches_bruteforce_stationary_welfare() {
    let mut rng = SplitMix64(0xAE66_0001);
    for case in 0..200 {
        let lambda = rng.range(0.2, 12.0);
        let mu = rng.range(0.5, 10.0);
        let reward = rng.range(1.0, 40.0);
        let cw = rng.range(0.1, 5.0);
        let sched = naor_toll(lambda, mu, reward, cw).unwrap();
        // Brute-force argmax over a generous threshold range. For
        // rho << 1 the welfare curve is asymptotically flat (blocking
        // vanishes), so the argmax is unidentifiable at fp precision:
        // the engine's threshold must ACHIEVE the brute-force best
        // welfare, and must equal the brute argmax whenever the peak
        // is sharp enough to identify (margin > 1e-6).
        let mut best_n = 0u64;
        let mut best_w = brute_welfare(lambda, mu, reward, cw, 0);
        for n in 1..=400u64 {
            let w = brute_welfare(lambda, mu, reward, cw, n);
            if w > best_w {
                best_w = w;
                best_n = n;
            }
        }
        let engine_w = brute_welfare(lambda, mu, reward, cw, sched.optimal_threshold);
        assert!(
            engine_w >= best_w - 1e-6,
            "case {case}: engine threshold {} achieves {engine_w} < brute best {best_w}",
            sched.optimal_threshold
        );
        let peak_margin = if best_n > 0 {
            (best_w - brute_welfare(lambda, mu, reward, cw, best_n - 1))
                .min(best_w - brute_welfare(lambda, mu, reward, cw, best_n + 1))
        } else {
            best_w - brute_welfare(lambda, mu, reward, cw, 1)
        };
        if peak_margin > 1e-6 {
            assert_eq!(
                sched.optimal_threshold, best_n,
                "case {case}: sharp peak (margin {peak_margin}) but engine {} vs brute {best_n}",
                sched.optimal_threshold
            );
        }
        let w_soc = brute_welfare(lambda, mu, reward, cw, sched.optimal_threshold);
        assert!(
            (w_soc - sched.social_welfare_optimal).abs() <= 1e-6 * w_soc.abs().max(1.0),
            "case {case}: welfare {} vs brute {w_soc}",
            sched.social_welfare_optimal
        );
        let w_self = brute_welfare(lambda, mu, reward, cw, sched.selfish_threshold);
        assert!((w_self - sched.social_welfare_selfish).abs() <= 1e-6 * w_self.abs().max(1.0));
    }
}

#[test]
fn naor_invariants_and_toll_bracket() {
    let mut rng = SplitMix64(0xAE66_0002);
    for _ in 0..300 {
        let lambda = rng.range(0.2, 12.0);
        let mu = rng.range(0.5, 10.0);
        let reward = rng.range(1.0, 40.0);
        let cw = rng.range(0.1, 5.0);
        let s = naor_toll(lambda, mu, reward, cw).unwrap();
        assert!(s.optimal_threshold <= s.selfish_threshold);
        assert!(s.social_welfare_optimal >= s.social_welfare_selfish - 1e-9);
        assert!(s.deadweight_loss_recovered >= 0.0);
        assert!(
            (s.deadweight_loss_recovered
                - (s.social_welfare_optimal - s.social_welfare_selfish).max(0.0))
            .abs()
                <= 1e-9
        );
        assert!(s.toll_low <= s.optimal_toll && s.optimal_toll <= s.toll_high);
        // Selfish threshold closed form: floor(R * mu / cw).
        let expected_self = ((reward * mu / cw).floor() as u64).min(10_000_000);
        assert_eq!(s.selfish_threshold, expected_self);
        if s.optimal_threshold > 0 && s.optimal_threshold < s.selfish_threshold {
            // The toll must make the (n_soc + 1)-th arrival unwilling
            // and the n_soc-th willing, in delay-cost units cw / mu.
            let step = cw / mu;
            assert!(
                (s.toll_low - (reward - (s.optimal_threshold as f64 + 1.0) * step).max(0.0)).abs()
                    <= 1e-9
            );
            assert!(
                (s.toll_high - (reward - s.optimal_threshold as f64 * step).max(s.toll_low)).abs()
                    <= 1e-9
            );
        }
    }
}

#[test]
fn kelly_kkt_conditions_on_random_instances() {
    let mut rng = SplitMix64(0xAE66_0003);
    for case in 0..300 {
        let n = 2 + rng.below(5);
        let weights: Vec<f64> = (0..n).map(|_| rng.range(0.1, 10.0)).collect();
        let capacity = rng.range(1.0, 40.0);
        let mins: Vec<f64> = (0..n).map(|_| rng.range(0.0, 0.4)).collect();
        let maxs: Vec<f64> = (0..n).map(|i| mins[i] + rng.range(0.5, 15.0)).collect();
        if mins.iter().sum::<f64>() > capacity {
            continue;
        }
        let alloc = kelly_allocate(&weights, capacity, Some(&mins), Some(&maxs)).unwrap();
        let lam = alloc.shadow_price;
        for i in 0..n {
            let x = alloc.rates[i];
            assert!(
                x >= mins[i] - 1e-12 && x <= maxs[i] + 1e-12,
                "case {case} bounds"
            );
            let ratio = weights[i] / x;
            if (x - mins[i]).abs() <= 1e-9 {
                assert!(
                    ratio <= lam * (1.0 + 1e-6) + 1e-9,
                    "case {case} min-bound KKT: {ratio} vs lambda {lam}"
                );
            } else if (x - maxs[i]).abs() <= 1e-9 {
                assert!(
                    ratio >= lam * (1.0 - 1e-6) - 1e-9,
                    "case {case} max-bound KKT: {ratio} vs lambda {lam}"
                );
            } else {
                assert!(
                    (ratio - lam).abs() <= 1e-6 * lam.max(1.0),
                    "case {case} interior KKT: w/x {ratio} vs lambda {lam}"
                );
            }
        }
        assert!(alloc.total_allocated <= capacity * (1.0 + 1e-9));
        let welfare: f64 = weights
            .iter()
            .zip(&alloc.rates)
            .map(|(w, x)| w * x.ln())
            .sum();
        assert!((welfare - alloc.social_log_welfare).abs() <= 1e-6 * welfare.abs().max(1.0));
    }
}

#[test]
fn kelly_unconstrained_closed_form() {
    // No binding bounds: x_i = capacity * w_i / sum(w), lambda = sum(w)/capacity.
    let weights = vec![1.0, 2.0, 3.0, 4.0];
    let alloc = kelly_allocate(&weights, 20.0, None, None).unwrap();
    for (i, &w) in weights.iter().enumerate() {
        assert!((alloc.rates[i] - 20.0 * w / 10.0).abs() <= 1e-9);
    }
    assert!((alloc.shadow_price - 0.5).abs() <= 1e-9);
    assert!((alloc.total_allocated - 20.0).abs() <= 1e-9);
}

#[test]
fn price_bounds_invariant_under_random_loads() {
    let mut rng = SplitMix64(0xAE66_0004);
    let dims = vec![
        ResourceDimension::new("cpu", 100.0, 0.8, 0.01, 5.0, 0.5, None).unwrap(),
        ResourceDimension::new("ram", 50.0, 0.7, 0.02, 9.0, 1.2, Some(1.0)).unwrap(),
    ];
    let mut ctl = CongestionController::new(dims, 0.25).unwrap();
    for _ in 0..2_000 {
        let usage = BTreeMap::from([
            ("cpu".to_string(), rng.range(0.0, 300.0)),
            ("ram".to_string(), rng.range(0.0, 150.0)),
        ]);
        let quote = ctl.observe_epoch(&usage).unwrap();
        for dim in ctl.dimensions() {
            let p = quote.resource_prices[&dim.id];
            assert!(
                p >= dim.min_price && p <= dim.max_price,
                "price {p} escaped [{}, {}] for {}",
                dim.min_price,
                dim.max_price,
                dim.id
            );
        }
    }
}

#[test]
fn price_fixed_point_at_target_and_monotone_response() {
    let dims =
        vec![ResourceDimension::new("cpu", 100.0, 0.8, 0.01, 100.0, 0.7, Some(1.0)).unwrap()];
    let mut ctl = CongestionController::new(dims, 0.0).unwrap();
    // Exactly at target load (80 of 100): the price is stationary.
    let at_target = BTreeMap::from([("cpu".to_string(), 80.0)]);
    for _ in 0..10 {
        let q = ctl.observe_epoch(&at_target).unwrap();
        assert!(
            (q.resource_prices["cpu"] - 1.0).abs() <= 1e-12,
            "fixed point drifted: {}",
            q.resource_prices["cpu"]
        );
    }
    // Sustained overload: strictly increasing until the cap region.
    let overload = BTreeMap::from([("cpu".to_string(), 100.0)]);
    let mut prev = 1.0;
    for _ in 0..5 {
        let q = ctl.observe_epoch(&overload).unwrap();
        assert!(
            q.resource_prices["cpu"] > prev,
            "overload must raise the price"
        );
        prev = q.resource_prices["cpu"];
    }
    // Sustained underload: strictly decreasing.
    let underload = BTreeMap::from([("cpu".to_string(), 10.0)]);
    for _ in 0..5 {
        let q = ctl.observe_epoch(&underload).unwrap();
        assert!(
            q.resource_prices["cpu"] < prev,
            "underload must lower the price"
        );
        prev = q.resource_prices["cpu"];
    }
}

#[test]
fn evaluate_request_toll_arithmetic() {
    let dims = vec![
        ResourceDimension::new("cpu", 100.0, 0.8, 0.5, 5.0, 0.5, Some(2.0)).unwrap(),
        ResourceDimension::new("ram", 50.0, 0.7, 0.25, 9.0, 0.5, Some(4.0)).unwrap(),
    ];
    let ctl = CongestionController::new(dims, 0.0).unwrap();
    // Toll = 3 * 2.0 + 2 * 4.0 = 14.
    let rich = pigou::AdmissionRequest::new(
        "r1",
        20.0,
        BTreeMap::from([("cpu".to_string(), 3.0), ("ram".to_string(), 2.0)]),
        3.0,
    )
    .unwrap();
    let d = ctl.evaluate_request(&rich).unwrap();
    assert!(d.admitted);
    assert!((d.base_toll - 14.0).abs() <= 1e-12);
    assert!((d.effective_tip - 3.0).abs() <= 1e-12);
    assert!((d.total_payment - 17.0).abs() <= 1e-12);
    assert!((d.net_surplus - 6.0).abs() <= 1e-12);
    let poor = pigou::AdmissionRequest::new(
        "r2",
        10.0,
        BTreeMap::from([("cpu".to_string(), 3.0), ("ram".to_string(), 2.0)]),
        0.0,
    )
    .unwrap();
    let d = ctl.evaluate_request(&poor).unwrap();
    assert!(!d.admitted);
    assert_eq!(
        d.rejection_reason,
        Some(pigou::RejectionReason::BelowBaseFee)
    );
    let huge =
        pigou::AdmissionRequest::new("r3", 1e6, BTreeMap::from([("cpu".to_string(), 101.0)]), 0.0)
            .unwrap();
    let d = ctl.evaluate_request(&huge).unwrap();
    assert!(!d.admitted);
    assert_eq!(
        d.rejection_reason,
        Some(pigou::RejectionReason::ExceedsSingleEpochCapacity)
    );
}

#[test]
fn from_bytes_mutation_fuzz_never_panics() {
    let mut rng = SplitMix64(0xAE66_0005);
    let dims = vec![ResourceDimension::new("cpu", 100.0, 0.8, 0.01, 5.0, 0.5, None).unwrap()];
    let ctl = CongestionController::new(dims, 0.25).unwrap();
    let original = ctl.to_bytes();
    assert!(CongestionController::from_bytes(&original).is_ok());
    for _ in 0..10_000 {
        let mut mutated = original.clone();
        match rng.below(3) {
            0 => {
                let pos = rng.below(mutated.len());
                mutated[pos] ^= 1u8 << rng.below(8);
            }
            1 => {
                let cut = rng.below(mutated.len());
                mutated.truncate(cut);
            }
            _ => {
                let pos = rng.below(mutated.len());
                mutated[pos] = rng.next_u64() as u8;
            }
        }
        let _ = CongestionController::from_bytes(&mutated);
    }
    for len in 0..48 {
        let junk: Vec<u8> = (0..len).map(|_| rng.next_u64() as u8).collect();
        let _ = CongestionController::from_bytes(&junk);
    }
}

#[test]
fn validation_errors_are_structured() {
    assert!(ResourceDimension::new("", 1.0, 0.5, 0.1, 1.0, 0.5, None).is_err());
    assert!(ResourceDimension::new("x", 0.0, 0.5, 0.1, 1.0, 0.5, None).is_err());
    assert!(ResourceDimension::new("x", 1.0, 1.0, 0.1, 1.0, 0.5, None).is_err());
    assert!(ResourceDimension::new("x", 1.0, 0.5, 2.0, 1.0, 0.5, None).is_err());
    assert!(ResourceDimension::new("x", 1.0, 0.5, 0.1, 1.0, 0.0, None).is_err());
    assert!(ResourceDimension::new("x", 1.0, 0.5, 0.1, 1.0, 2.5, None).is_err());
    assert!(ResourceDimension::new("x", 1.0, 0.5, 0.1, 1.0, 0.5, Some(9.0)).is_err());
    assert!(naor_toll(0.0, 1.0, 1.0, 1.0).is_err());
    assert!(naor_toll(1.0, 1.0, -1.0, 1.0).is_err());
    assert!(kelly_allocate(&[], 10.0, None, None).is_err());
    assert!(kelly_allocate(&[1.0], 0.0, None, None).is_err());
    assert!(kelly_allocate(&[1.0, -1.0], 10.0, None, None).is_err());
    let mut ctl = CongestionController::new(
        vec![ResourceDimension::new("cpu", 100.0, 0.8, 0.01, 5.0, 0.5, None).unwrap()],
        0.0,
    )
    .unwrap();
    assert!(ctl
        .observe_epoch(&BTreeMap::from([("gpu".to_string(), 1.0)]))
        .is_err());
    assert!(ctl
        .observe_epoch(&BTreeMap::from([("cpu".to_string(), -1.0)]))
        .is_err());
}

#[test]
fn snapshot_roundtrip_preserves_quotes() {
    let dims = vec![
        ResourceDimension::new("cpu", 100.0, 0.8, 0.01, 5.0, 0.5, None).unwrap(),
        ResourceDimension::new("ram", 50.0, 0.7, 0.02, 9.0, 1.2, Some(1.0)).unwrap(),
    ];
    let mut ctl = CongestionController::new(dims, 0.25).unwrap();
    let usage = BTreeMap::from([("cpu".to_string(), 95.0), ("ram".to_string(), 20.0)]);
    ctl.observe_epoch(&usage).unwrap();
    let restored = CongestionController::from_bytes(&ctl.to_bytes()).unwrap();
    assert_eq!(restored.to_bytes(), ctl.to_bytes());
    assert_eq!(
        restored.quote().resource_prices,
        ctl.quote().resource_prices
    );
}

#[test]
fn snapshot_rejects_inflated_dimension_count_header() {
    let mut bad = Vec::from(*b"PG01");
    bad.extend_from_slice(&0.01_f64.to_le_bytes()); // base_token_price
    bad.extend_from_slice(&0_u64.to_le_bytes()); // epoch
    bad.extend_from_slice(&10_000_u64.to_le_bytes()); // count
    assert!(matches!(
        CongestionController::from_bytes(&bad),
        Err(pigou::PigouError::CorruptedSnapshot(_))
    ));
}
