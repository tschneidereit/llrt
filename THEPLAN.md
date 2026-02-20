## WASI parity plan (live)

### Current blockers
- The biggest gap is intentional feature exclusion: `base-wasm` removes `child-process`, `dgram`, `dns`, `https`, `net`, `os`, and `tls`.
- Native networking modules are tied to Tokio/native stacks.
- Native JS test harness depends on `node:net` and `node:child_process`.

### Feasibility classification
- High feasibility: `dns`, `net`, `dgram` via WASI sockets/name-lookup backends.
- Medium feasibility: `http`/`https` parity by deepening the existing WASI fetch path.
- Medium/low feasibility: partial `os` and `process` parity with capability-gated behavior.
- Fundamentally blocked (for now): full `child_process`/`cluster` parity.

### Plan and status
- [x] Phase 0: Build/tooling hardening
	- [x] Add dedicated wasm build/check targets in `Makefile` (`build-wasm`, `check-wasm`)
	- [x] Add CI-safe WASI job that builds `llrt_wasm` only (`.github/workflows/ci.yml`)
	- [x] Fail fast when building `llrt` bin for wasm target (`llrt/src/main.rs` compile error guidance)
	- [x] Validate with `cargo +nightly check -p llrt_wasm --target wasm32-wasip2 --no-default-features --features wasm`
	- [x] Validate fail-fast guard with `cargo +nightly check -p llrt --target wasm32-wasip2 --no-default-features --features wasm`

- [ ] Phase 1: Network baseline (`dns`, `net`, `dgram`)
	- [ ] Add WASI-backed `dns` primitives first (lookup + reverse where available)
	- [ ] Layer `net` socket client support on top of WASI sockets
	- [ ] Add minimal `dgram` support if runtime socket APIs allow it

- [ ] Phase 2: HTTP/TLS behavior
	- [ ] Continue aligning `http`/`https` semantics via WASI fetch adapters
	- [ ] Document unsupported low-level TLS/socket knobs explicitly

- [ ] Phase 3: Runtime parity (`os`/`process` subset)
	- [ ] Capability-aware subset and deterministic unsupported errors

- [~] Phase 4: Test parity
	- [x] Add WASI-safe test runner entry (`@llrt/test/index_wasi`)
	- [x] Wire `llrt_wasm` `test` command to use WASI-safe runner
	- [x] Add `test-wasm-smoke` make target and validate in wasmtime
	- [x] Resolve `node:assert` export shape issue (`strictEqual` path)
	- [x] Add `strictEqual`/`notStrictEqual` (and `equal`/`notEqual` aliases) to `llrt_assert`
	- [x] Add unit coverage for `strictEqual` and `notStrictEqual`
	- [x] Split CI tests into capability profiles (`native`, `wasi-core`, `wasi-network`)
		- [x] Add `wasi-core-smoke` CI job running `make test-wasm-smoke`
		- [x] Add dedicated `wasi-network-smoke` lane for network-focused compatibility tests

### Validation snapshot
- `node build.mjs` succeeds and bundles `bundle/js/@llrt/test/index_wasi.js`
- `cargo +nightly check -p llrt_wasm --target wasm32-wasip2 --no-default-features --features wasm` succeeds
- `make test-wasm-smoke` runs in wasmtime; current result: 16/16 passing
- `make test-wasm-network` runs in wasmtime; current result: 2/2 passing
- Focused native `assert` test execution is currently blocked in this environment by missing `cmake` (needed by transitive native dependency build)