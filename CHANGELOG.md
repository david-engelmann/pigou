# Changelog

All notable changes to `pigou` are documented in this file.

## Unreleased

- Suite hygiene: added `deny.toml`, set crate `homepage` to `https://david-engelmann.github.io/scalepan/`, documented `scalepan` Q17 (`externality_stability.json`, elasticity=0.0 unmeasurable as registered), linked `cambist v1.0.0` + live WASM playground and the `scalepan` empirical report site, and decoupled `macos` from blocking GitHub Release creation in `release.yml`.

## [0.4.3] - 2026-12-10

### Changed
- Updated `README.md` (`Did It Actually Work`) and `assets/money-shot.svg` with strong-baseline `scalepan` v0.5 margins, multi-seed spreads, and honest verdicts.
- Removed the redundant `package.homepage` key from `crates/pigou/Cargo.toml` to eliminate the Cargo manifest warning.

## [Unreleased]

### Changed
- Launch-readiness packaging & polish: `crates/pigou/LICENSE` for clean `.crate` archives, Python package `__version__`, live CI badge in `README.md`, automated GitHub Release artifact upload in `release.yml`, `wasm32`-safe `usize::try_from` length decoding in `from_bytes`, remaining-byte bounds guard in `CongestionController::from_bytes`.
- Upgraded `pigou-py` Python bindings from `pyo3 0.24` to `pyo3 0.30.1` (`abi3-py39`), added `docs/` API reference and index, and refreshed `assets/demo.svg` via `docs/demo/capture.py`.

### Added
- Phase 1 correctness hardening (brief §5, gates G1-G4):
  `crates/pigou/tests/phase1_oracles.rs` (10 tests) checks the Naor
  schedule against a brute-force stationary-distribution welfare
  computation on 200 random instances (for rho << 1 the welfare
  curve is asymptotically flat, so the oracle requires the engine's
  threshold to achieve the brute-force best welfare, and to equal
  the brute argmax whenever the peak is sharp), the toll bracket
  and selfish-threshold closed form on 300 instances, Kelly KKT
  conditions on 300 random bounded instances plus the unconstrained
  closed form, the controller's price-bounds invariant across 2,000
  randomized epochs with its fixed point at target load, and a
  10,000-mutation `from_bytes` fuzz that must never panic. Test
  counts: **14 Rust** (4 unit + 10 integration), **10 Python**.

## [0.4.2] - 2026-12-09

### Documentation
- Added one-line `pip install pigou` and `cargo add pigou` install commands to the top of the `README.md` quickstart, `docs/README.md`, and `docs.rs` crate docs.

## [0.4.1] - 2026-12-08

### Fixed
- Switched relative `README.md` asset and documentation links to canonical GitHub URLs so images and links render on `crates.io` and PyPI.

### Changed
- Added `homepage` metadata to `crates/pigou/Cargo.toml` and updated `Cargo.lock` (`serde` / `serde_core` `1.0.230`).

## [0.4.0] - 2026-11-30

### Added
- Step-size stability bounds for the EIP-1559 price loop. The update
  linearized around its fixed point has multiplier `1 - s * eps`
  (`s` = step size, `eps` = demand elasticity at the fixed point), so
  the loop converges iff `s * eps < 2` and converges without
  overshoot iff `s * eps <= 1`. New API: `StepStability`
  (`Monotone` / `DampedOscillation` / `MarginalPeriodTwo` /
  `Unstable`), `classify_step_size`, `max_stable_step_size` (`2/eps`),
  `max_monotone_step_size` (`1/eps`), `DimensionStability`, and
  `CongestionController::stability_report`, which requires an
  elasticity for every managed dimension so no loop is silently
  omitted from a report.
- Per-tenant budget caps: `AdmissionRequest::with_tenant` (new
  `tenant_id` field, empty = untenanted) and
  `CongestionController::set_tenant_budget` /
  `tenant_budget` / `remove_tenant_budget` / `tenant_budgets`. A cap
  binds on total admitted spend (base tolls + effective tips) summed
  over the tenant's requests within one `clear_epoch`; requests that
  would cross it are rejected with the new
  `RejectionReason::TenantBudgetExhausted` (counted in the new
  `EpochClearResult::rejected_tenant_budget`) and consume no
  capacity. Budgets round-trip through the binary snapshot as a
  trailing section; pre-0.4.0 snapshots load with no caps.
- Oracles (`crates/pigou/tests/phase2_stability_budgets.rs`,
  10 tests): classifier boundaries at gain 1 and 2 exactly; the
  bound proven against the actual closed loop under isoelastic
  demand: monotone convergence without overshoot at gain 0.125,
  decaying oscillation at gain 1.5, and a persistent limit cycle at
  gain 3.2 (the falsifiability leg); stability-report coverage and
  error paths; budget caps binding per tenant per epoch, exact-cap
  admission, spend reset across epochs, zero-cap blocking, budget
  rejections consuming no capacity, and snapshot round-trip plus
  legacy-snapshot compatibility. The
  benchmark gains a stability-and-budget leg (storm loops at gain
  0.18 monotone under unit elasticity; closed-loop step load
  converged at epoch 67; tenant burst admitted 1 of 3 under a 10.0
  cap at 6.0 per request); the main storm line is unchanged
  (65,220.1 welfare, 0 429s). Test counts: **24 Rust** (4 unit +
  20 integration, plus 1 doc test), **13 Python**.

## [0.1.0] - 2026-11-27

### Added
- Multi-resource EIP-1559 / Kelly primal-dual shadow-price controller (`ResourceDimension`, `CongestionController`, `AdmissionRequest`, `clear_epoch`, `kantor_shadow_price`) with deterministic binary snapshots (`to_bytes` / `from_bytes` + Python `pickle`).
- Exact Pinhas Naor (1969) M/M/1 welfare-optimal queue cutoff and Pigouvian entry toll solver (`naor_toll -> NaorSchedule`) with overflow-free state-reversal symmetry and $\rho = 1$ Taylor continuity.
- Kelly, Maulloo & Tan (1998) constrained proportional-fairness rate allocator (`kelly_allocate -> KellyAllocation`).
- Pure-Rust `#![forbid(unsafe_code)]` core crate (`wasm32-unknown-unknown` compatible) + `PyO3` `abi3-py39` bindings, PEP 561 `.pyi` stubs, and 300-epoch congestion storm benchmark (`benchmarks/bench_congestion_storm.py`).
