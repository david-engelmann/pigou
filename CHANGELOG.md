# Changelog

All notable changes to `pigou` are documented in this file.

## [Unreleased]

### Added
- Phase 1 correctness hardening (brief §5, gates G1–G4):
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

## [0.1.0] - 2026-11-27

### Added
- Multi-resource EIP-1559 / Kelly primal-dual shadow-price controller (`ResourceDimension`, `CongestionController`, `AdmissionRequest`, `clear_epoch`, `kantor_shadow_price`) with deterministic binary snapshots (`to_bytes` / `from_bytes` + Python `pickle`).
- Exact Pinhas Naor (1969) M/M/1 welfare-optimal queue cutoff and Pigouvian entry toll solver (`naor_toll -> NaorSchedule`) with overflow-free state-reversal symmetry and $\rho = 1$ Taylor continuity.
- Kelly, Maulloo & Tan (1998) constrained proportional-fairness rate allocator (`kelly_allocate -> KellyAllocation`).
- Pure-Rust `#![forbid(unsafe_code)]` core crate (`wasm32-unknown-unknown` compatible) + `PyO3` `abi3-py39` bindings, PEP 561 `.pyi` stubs, and 300-epoch congestion storm benchmark (`benchmarks/bench_congestion_storm.py`).
