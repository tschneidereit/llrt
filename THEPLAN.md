## WASI parity plan (live)

### Current blockers
- The biggest gap is intentional feature exclusion: `base-wasm` removes `child-process`, `dgram`, `dns`, `https`, `net`, `os`, and `tls`.
- Native networking modules are tied to Tokio/native stacks.
- Native JS test harness depends on `node:net` and `node:child_process`.
- `llrt_net` and `llrt_dgram` on `wasm32-wasip2` currently hit `tokio`/`std::os::wasi` unstable `wasip2` usage on this nightly/toolchain.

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
	- [x] Add WASI-backed `dns` primitives first (lookup + reverse where available)
	  - [x] Enabled `dns` in `base-wasm`
	  - [x] Added WASI DNS backend for `localhost` + literal IPs
	  - [x] Validated via `test-wasm-network` and WASI `dns.test.js` (7/7)
	- [ ] Layer `net` socket client support on top of WASI sockets
	  - [ ] Blocked on Tokio/net `wasip2` unstable API usage for current toolchain; needs upstream/toolchain change or WASI-specific backend rewrite
	- [ ] Add minimal `dgram` support if runtime socket APIs allow it
	  - [ ] Blocked on same Tokio/net `wasip2` instability for current toolchain

- [ ] Phase 2: HTTP/TLS behavior
	- [ ] Continue aligning `http`/`https` semantics via WASI fetch adapters
	- [x] Document unsupported low-level TLS/socket knobs explicitly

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
		- [~] Make `make test-wpt` work for the WASI port
			- [x] Added `make test-wpt-wasm-smoke` and `make test-wpt-wasm`
			- [x] Verified WPT path executes in WASI runner
			- [x] Removed previous `wit-bindgen` inter-task-wakeup panic in full WPT runs
		- [~] Make as much of `make test-wpt` pass as possible
			- [x] Improved `console` WPT smoke from 2/5 to 5/5
			- [x] Fixed console namespace prototype-chain mismatch
			- [x] Improved HTTP request/response WPT targeted slice from 4/37 to 7/37 passing
			- [x] Fixed WASI fetch bad-port behavior (`request-bad-port.any.js` now passes)
			- [x] Fixed Response defaults (`type`, `body`, `statusText`) for constructor/static paths
			- [x] Added immutable header-guard enforcement for `Response.error()` headers
			- [x] Added Request shape fields (`destination`, `referrer`, `referrerPolicy`, `credentials`) and fixed `Request.clone` method bug
			- [x] Added compatibility handling for `TextDecoder.decode(input?, options?)`
			- [x] Added UTF-8 streaming state handling in `TextDecoder` (`{ stream: true }` + flush)
			- [x] Improved HTTP request/response WPT targeted slice from 7/37 to 14/37 passing
			- [x] Added request/header/fetch validation fixes (`set-cookie` filtering, `no-cors` method checks, `priority` validation, request navigation flags)
			- [x] Added `formData()` handling for URL-encoded payloads and stricter multipart rejection semantics
			- [x] Added WASI fetch fallback behavior for `web-platform.test` DNS failures in test harness runs
			- [ ] Remaining HTTP failures are dominated by missing `ReadableStream` body semantics and stricter Request init validation (`window`, `cache`, invalid URL/relative URL handling)
			- [ ] Encoding WPT slice still failing in non-UTF8 labels and UTF-16 streaming edge cases
			- [ ] Large remaining WPT failures clustered in fetch/request/response, encoding edge-cases, and webcrypto tentative features

### Validation snapshot
- `node build.mjs` succeeds and bundles `bundle/js/@llrt/test/index_wasi.js`
- `cargo +nightly check -p llrt_wasm --target wasm32-wasip2 --no-default-features --features wasm` succeeds
- `make test-wasm-smoke` runs in wasmtime; current result: 16/16 passing
- `make test-wasm-network` runs in wasmtime; current result: 4/4 passing
- WASI `dns` unit slice runs: 7/7 passing (`test -d bundle/js/__tests__/unit dns`)
- WASI WPT smoke (`console`) currently: 5/5 passing
- WASI WPT request/response slice (`test -d bundle/js/__tests__/wpt fetch.api.request fetch.api.response`) currently: 14/37 passing
- WASI WPT encoding slice (`test -d bundle/js/__tests__/wpt encoding`) currently: 7/18 passing
- Full `make test-wpt-wasm` executes without prior async panic; still many functional WPT failures remain
- Targeted request/response WPT runs currently end with a QuickJS runtime teardown assert after execution (`JS_FreeRuntime`), even though individual test results are emitted
- Focused native `assert` test execution is currently blocked in this environment by missing `cmake` (needed by transitive native dependency build)