# MaddyLab — Status

MaddyLab is a fork of **Bowerbird 0.2.1** (upstream commit
`b11862031f3ae88233aadb03c5b40bba006d8ec0`, "Release 0.2.1 (#43)", 2026-12-04).
The full upstream git history was imported unchanged and `origin` still points at
`https://github.com/jolovicdev/bowerbird.git`, so upstream fixes can be merged.

- **Tickets:** [`Tickets.md`](Tickets.md) holds the plan, every ticket and its
  result. SB-001–003, 005, 010–015, 020–026, 030–034, 040–045, 050–055, 057 and
  060–063 are DONE; SB-044, 056, 058 and 066 are deferred.
- **Design input:** [`PLAN.md`](PLAN.md).
- **Agent rules:** [`AGENTS.md`](AGENTS.md).
- **Build and toolchain:** [`BUILD.md`](BUILD.md) covers Windows (verified) and
  WSL2/Ubuntu. Rust is pinned by `rust-toolchain.toml` (`1.99.1`); MSVC Build
  Tools, CMake, libclang (on-device builds), PDFium 7881, UI dependencies and
  `ui/build` are provisioned and verified.
- **What is built:** the default build is cloud-only — keyword search, all
  model features, Google Docs, images, email and the `/api/v1` mobile API; the
  `local-models` feature adds embedding, OCR, transcription and speech.
- **Checks:** `cargo fmt --all --check`, clippy with `-D warnings` for the
  cloud and on-device graphs, `cargo test --workspace --locked` (250 tests,
  1 ignored) for both, `npm --prefix ui run check`, `npm --prefix ui run build`
  and the 13 keyless Playwright flows all pass. The server starts, answers
  `GET /api/notebooks` with the bearer token (401 without it), and serves the
  built UI. Live tests are opt-in through `MADDYLAB_LIVE=1`; see
  [`docs/LIVE_TESTS.md`](docs/LIVE_TESTS.md).
- **Data compatibility:** a checked-in 0.2.1 library and `settings.toml`
  (`tests/fixtures/v0.2.1`) open, index, render and re-import unchanged;
  `cargo test -p maddylab-core fixture` pins the old shapes.
- **Scope of the import:** tracked source tree only. No `target/`, `dist/`,
  `node_modules/`, `vendor/` or `ui/build/` artifacts are committed.
