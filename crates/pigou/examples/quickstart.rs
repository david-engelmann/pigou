use std::collections::BTreeMap;

use pigou::{kelly_allocate, naor_toll, AdmissionRequest, CongestionController, ResourceDimension};

fn main() -> Result<(), pigou::PigouError> {
    let dims = vec![
        ResourceDimension::new("input_tpm", 100_000.0, 0.80, 1e-6, 1.0, 0.125, Some(0.0008))?,
        ResourceDimension::new("kv_blocks", 512.0, 0.75, 1e-4, 50.0, 0.125, Some(0.04))?,
    ];
    let mut ctrl = CongestionController::new(dims, 0.0002)?;

    let requests = vec![
        AdmissionRequest::new(
            "interactive_fix",
            32.0,
            BTreeMap::from([("input_tpm".into(), 6_000.0), ("kv_blocks".into(), 12.0)]),
            3.0,
        )?,
        AdmissionRequest::new(
            "speculative_retry",
            1.2,
            BTreeMap::from([("input_tpm".into(), 8_000.0), ("kv_blocks".into(), 24.0)]),
            0.0,
        )?,
    ];

    let cleared = ctrl.clear_epoch(&requests, true)?;
    println!(
        "Admitted: {:?} | Next shadow price: {:.6}",
        cleared.admitted_ids, cleared.next_quote.composite_token_price
    );

    let naor = naor_toll(9.5, 10.0, 12.0, 1.5)?;
    println!(
        "Naor threshold: n*={} (vs selfish={}), toll*={:.3}",
        naor.optimal_threshold, naor.selfish_threshold, naor.optimal_toll
    );

    let kelly = kelly_allocate(&[10.0, 30.0, 60.0], 100_000.0, None, None)?;
    println!("Kelly TPM shares: {:?}", kelly.rates);
    Ok(())
}
