# Changelog

All notable changes to `pigou` are documented in this file.

## [0.1.0] - 2026-11-27

### Added
- Multi-resource EIP-1559 / Kelly primal-dual shadow-price controller (`ResourceDimension`, `CongestionController`, `AdmissionRequest`, `clear_epoch`, `kantor_shadow_price`) with deterministic binary snapshots (`to_bytes` / `from_bytes` + Python `pickle`).
- Exact Pinhas Naor (1969) M/M/1 welfare-optimal queue cutoff and Pigouvian entry toll solver (`naor_toll -> NaorSchedule`) with overflow-free state-reversal symmetry and $\rho = 1$ Taylor continuity.
- Kelly, Maulloo & Tan (1998) constrained proportional-fairness rate allocator (`kelly_allocate -> KellyAllocation`).
- Pure-Rust `#![forbid(unsafe_code)]` core crate (`wasm32-unknown-unknown` compatible) + `PyO3` `abi3-py39` bindings, PEP 561 `.pyi` stubs, and 300-epoch congestion storm benchmark (`benchmarks/bench_congestion_storm.py`).
