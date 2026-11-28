# Contributing to `pigou`

Contributions are welcome! `pigou` maintains strict determinism, zero `unsafe` code, and zero runtime network/async dependencies in the core Rust crate.

## Local Verification Gates

Run all checks before opening a pull request:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo check -p pigou --target wasm32-unknown-unknown
cargo test --workspace
./.venv/bin/maturin develop --release --manifest-path crates/pigou-py/Cargo.toml
./.venv/bin/python -m mypy.stubtest pigou
./.venv/bin/mypy --strict tests/ examples/ benchmarks/
./.venv/bin/pytest tests/
./.venv/bin/python benchmarks/bench_congestion_storm.py
```

## Engineering Rules

1. `#![forbid(unsafe_code)]` must remain enabled in `crates/pigou`.
2. `crates/pigou` must carry zero Python/`pyo3` dependencies (`serde` and `thiserror` only) and compile cleanly on `wasm32-unknown-unknown`.
3. Any stochastic operation must accept an explicit `u64` seed via pure-Rust `SplitMix64` — never read OS entropy or wall-clock time in core logic.
4. All invalid inputs (`NaN`, `Inf`, out-of-range probabilities, non-positive costs/capacities) must return typed `thiserror` variants mapped to Python `ValueError`.
