# TODO

## Recently Completed ✅

### Docs audit sync (2025-12-04)
- [x] Test count **689** (292 unit + `proof_pipeline` 3); **8** binary formats in ARCHITECTURE
- [x] **MCP content cap** — `MCP_MAX_CONTENT_BYTES` (16 MiB) + `test_mcp_rejects_oversized_content`
- [x] Kani → `formalmethods` migration documented; `docs/index.html` / MCP_IMPLEMENTATION counts updated

### Audit fixes + repair throughput (2026-12-03)
- [x] **Housekeeping** — deleted stale `OPTIMIZATION_SUMMARY.txt`, dead `plugin_config.toml`, `mutants.out.old/`; dropped redundant MCP examples (`mcp_repair_json.rs`, `mcp_server_usage.rs` — `mcp_multi_format.rs` covers both)
- [x] **`formalmethods` dev-dep** — path dep on `../formalmethods-rs` → crates.io `version = "0.2"` (API verified identical); fresh clones can `cargo test` again
- [x] **`Cargo.lock` tracked** — removed from `.gitignore` for reproducible binary builds
- [x] **Repair speed** — span-copy scanning + `contains` gates + `prev_char_is_word` guard ordering in JSON pipeline; ~3.8s → ~1.5s on 6.6MB damaged JSON (noisy host); `push_char` deleted; tests 667 → **684**
- [x] **Docs resynced** — README, SPEC, ARCHITECTURE, docs/* test counts → 684; CHANGELOG Unreleased updated

### Mutation testing expansion + formalmethods proofs (2026-12-02)
- [x] **`format_detection.rs` → 0 missed mutants** (115 mutants: 113 caught, 2 unviable) — was 44 missed; killed via `mutation_guard_*` tests plus removal of 3 provably dead/equivalent code paths (YAML per-line colon scan, diff `l.len() > 2`, markdown ```` ``` ```` disjunct subsumed by `` ` ``)
- [x] **`pattern.rs` mutation guards** — `mutation_guard`/proof tests for `word_char_len_at`, `prev_char_is_word`, `skip_whitespace_bytes`, `push_char`, `utf8_char_len`
- [x] **formalmethods bounded proofs** (`formalmethods = { path = "../formalmethods-rs", version = "0.2" }` dev-dep) — `proof::verify`/`verify_with` harnesses in `src/pattern.rs` (6 proofs: utf8_char_len partition over all 256 bytes, char-semantic oracles for the byte scanners, replace_word_any idempotence) and `src/format_detection.rs` (detect sanity over 18-symbol alphabet³: known format, confidence ∈ [0,1], API agreement). Panics inside a harness report `Violated`, so proofs double as never-panics checks
- [x] **Dead-code findings from mutation analysis** — `is_yaml_like` per-line rescan was unreachable (`trimmed.contains(":")` subsumes it); diff `' '`-prefix disjunct was dead because lines are trimmed before prefix checks; `l.len() > 2` redundant given `nth(2).is_some_and`; ```` ``` ```` check subsumed by `` ` ``

### Formal validation (2026-12-01)
- [x] **Formal-invariants suite** (`tests/formal_invariants.rs`, 14 tests) — bounded exhaustive verification (16-symbol alphabets: all formats ≤ len 3, JSON ≤ len 4), exhaustive single-fault binary corruption, exhaustive single-deletion damage model, FLAC/RIFF tiny-input idempotency sweeps, proptest convergence/determinism laws
- [x] ~~Kani proofs~~ → removed 2025-12-04; replaced by `tests/proof_pipeline.rs` + existing `formalmethods` harnesses
- [x] **Miri** clean on byte-manipulation modules (image/audio/binary_detection/pattern/json/json_util/streaming/format_detection); formal suite passes with `-C overflow-checks=on` release
- [x] **8 real bugs found & fixed** — XML divergent closer-rewriting, CSV quote ping-pong + divergent header rows, JSON comma/dot/prose-byte-length/brace-wrap idempotency, diff header layering, WebP/WAV/MP3 validators weaker than their repairers (now chunk-walking, spec-exact)
- [x] **SPEC.md "Formal validation" section** — invariants I1–I6, evidence tiers, documented deviations (MP3 trailing-null normalization; stabilization scope)
- [x] Tests 637 → **651**; clippy 0 warnings; all pre-existing suites green throughout

### WebP + FLAC media repair (2026-12-01)
- [x] **WebP** — `WebpRepairer`/`WebpValidator` in `src/image.rs` (RIFF container: tag case fixes, size recompute, chunk clamping; opaque payloads never dropped)
- [x] **FLAC** — `FlacRepairer`/`FlacValidator` in `src/audio.rs` (signature case fix, metadata-block length clamping + is-last flag; valid/foreign data untouched)
- [x] **Detection** — `binary_detection.rs`: webp (RIFF+WEBP, case-variant 0.8), flac (`fLaC`, case-variant 0.8); `BINARY_FORMATS` deduped to a single source re-exported by `lib.rs`
- [x] **CLI + example** — help text updated; `binary_repair.rs` demo sections; `repair-binary --format webp|flac` end-to-end smoke tested
- [x] **Tests** — 602 → **637** (16 unit, 10 integration, 9 comprehensive); clippy 0 warnings
- [x] **Docs synced** — README, SPEC, ARCHITECTURE, docs/* (incl. `docs/index.html` stats, missed by the .md-only audit)

### Docs audit & sync (2026-12-01)
- [x] **Full markdown audit** — verified every claim against code and `cargo test`
- [x] **Test counts resynced** — 596/578/235/217/361 → **602** (241 unit + 20 `src/main.rs` + 341 integration) across README, SPEC, ARCHITECTURE, `docs/INDEX.md`, `docs/TEST_SUMMARY.md`, `docs/ARCHITECTURE.md`, `docs/MCP_IMPLEMENTATION.md`, MEMORY
- [x] **Streaming API examples fixed** — `process(..., Some("json"))` → `process(..., "json")` (signature takes `&str`; `"auto"` sentinel) in README + SPEC
- [x] **CHANGELOG** — added missing `[0.2.12]` entry; 0.2.9 test count aligned to 450
- [x] **Accuracy fixes** — MCP error message (`missing field 'content'`), removed false "caching" claim (`docs/MCP_SERVER.md`), `create_binary_validator` added to SPEC API list, AGENTS.md trait naming (`Repair`, not `Repairer`)
- [x] **Verification** — `cargo test`: 602/602 passing

### Docs hub & doc sync (2026-11-13)
- [x] **`docs/index.html`** — crate-first HTML hub (crates.io, docs.rs, library hero, lib/CLI/MCP surfaces)
- [x] **Doc alignment** — README, `docs/INDEX.md`, `docs/TEST_SUMMARY.md`, SPEC version/test counts → **0.2.12** / **596 tests**
- [x] **Verification** — `cargo test` and `cargo clippy --all-targets` green

### Optimization pass (post-v0.2.11)
- [x] **Lean cleanup** — removed unused `arbitrary` dev-dep; dedup JSON trailing-prose scan (`src/json.rs`), object-field extraction (`src/json_util.rs`), diff hunk validation (`src/diff.rs`)
- [x] **JSON hot-path performance** — replaced `Vec<char>` scanners with byte-oriented `&[u8]` scanning via shared helpers in `src/pattern.rs`; UTF-8-aware advancement; reduced `to_lowercase()` allocations in boolean/null normalization
- [x] **Structural dedup** — macro-generated text-format dispatch in `src/lib.rs` (constructor/validator/explain paths register in one place)
- [x] **`GenericRepairer`** internals: `&mut self` → `&self` (never mutated)
- [x] **Repo hygiene** — `mutants.out/` ignored; docs synced (README, SPEC, ARCHITECTURE, docs/INDEX, docs/TEST_SUMMARY, docs/STREAMING_FEATURE, docs/CHANGELOG)
- [x] **Verification** — 596 tests pass; clippy 0 warnings; release build clean; benches confirm no regression on valid-input paths and ~19% improvement on malformed-input hot path

### v0.2.10–v0.2.11 (binary media)
- [x] **Media file repair** — PNG, JPEG, WAV, MP3, MP4, MOV binary repair
- [x] **BinaryRepair trait** — byte-level repair with BinaryValidator
- [x] **Binary format detection** — magic bytes auto-detection for 6 media formats
- [x] **CLI `repair-binary` subcommand** — `anyrepair repair-binary <file> --format png`
- [x] **Real-world corpus** — checked-in LLM/API damage samples (`tests/corpus_tests.rs`)
- [x] Removed the `strict` feature (optional `serde_json`) for a leaner dependency tree
- [x] Integration tests for all media formats; **578 tests**

### v0.2.9
- [x] **`detect_format_with_confidence`** — expose detection confidence via `DetectionResult`
- [x] **Docker container** — multi-stage `Dockerfile` for `anyrepair` + `anyrepair-mcp`
- [x] **MCP binary version** — sync with `CARGO_PKG_VERSION`
- [x] Integration tests for smart quotes, boolean variants, prose extraction
- [x] Docs synced (README, SPEC, CHANGELOG, TODO); **450 tests**

### v0.2.8
- [x] CLI: `--diff`, `--dry-run`, `--json`, `--min-confidence`, `--explain`, `--color`
- [x] Shell completions (`clap_complete`)
- [x] LLM JSON strategies: smart quotes, boolean variants, prose extraction
- [x] `strict` feature flag; golden master + properties/env tests

### v0.2.6–0.2.7
- [x] Lean deps, `json_util`, heuristic validators
- [x] Auto-detect properties/env; criterion benches; validator bugfixes

## Current Priorities 🚀

### High
- [x] **Mutation testing (scoped)** — `.cargo/mutants.toml`, `docs/MUTATION_TESTING.md`; `repairer_base` 0 missed; `format_detection` `mutation_guard_*` tests; re-run JSON/pattern/json_util when disk allows
- [x] **Real-world corpus** — checked-in samples from LLM / API failures

### Medium
- [x] **Expose detection confidence in CLI** — `repair --json` includes `detection_confidence`

## Planned Features 📋

### Formats
- [ ] **Protobuf** — Binary/text protobuf repair (research scope)
- [x] **Media formats** — PNG, JPEG, WAV, MP3, MP4, MOV (v0.2.10)
- [x] **WebP** — RIFF-based image format (unreleased: `WebpRepairer`, detection, CLI, tests)
- [x] **FLAC** — Free Lossless Audio Codec (unreleased: `FlacRepairer`, detection, CLI, tests)
- [ ] **WebM/MKV** — Matroska container format

### Repair quality
- [ ] **Format-preserving repairs** — Whitespace, comments, key order
- [ ] **Schema-guided repair** — JSON Schema to coerce types / fill defaults

### Platform
- [ ] **Web UI** — Browser-based repair
- [ ] **REST API** — HTTP `POST /api/repair`
- [x] **Docker image** — Containerized CLI/MCP (`Dockerfile` in repo; local build only — **no registry/CI publish**, out of scope)

### Testing
- [x] **Mutation testing (scoped)** — see `docs/MUTATION_TESTING.md`; `repairer_base` 0 missed, `format_detection` 0 missed (2026-12-02), `pattern.rs` re-run in progress; `json.rs` / `json_util.rs` remain (largest files, longest runs)
- [x] Golden master + properties/env suites

## Out of scope (explicit)

- **Docker registry / CI image publish** — keep `Dockerfile` for optional local use only; do not add GHCR, Docker Hub, or image-promotion workflows unless the user asks.

## Ideas 💡

- Language bindings (Python/PyO3, Node.js, Go)
- WASM bindings for browser use
- Single-pass byte-oriented repair for large inputs
- gRPC/WebSocket streaming repair API

### Competitive intelligence (researched Jul 2026)
Competitors: `json_repair` (Python), `jsonrepair` (JS), `repairjson` (Rust+PyO3), `safe-json-repair`, schema-guided JS tools.

Shipped vs competitors:
- [x] **Smart quote normalization**
- [x] **Prose/preamble extraction**
- [x] **Boolean variant recognition** (`yes`/`no`, `on`/`off`)
- [x] **Format-detection confidence** in public API
- [ ] **Schema-guided repair**
- [ ] **WASM bindings**
- [ ] **Python bindings (PyO3)**
- [ ] **Hosted REST API**

## Known Issues (Fixed) ✅

- [x] YAML validator too permissive
- [x] Per-format CLI subcommand duplication
- [x] Heavy parser dependency tree
- [x] Stale MCP server version string

---

See also: [ARCHITECTURE.md](ARCHITECTURE.md) · [SPEC.md](SPEC.md) · [docs/CHANGELOG.md](docs/CHANGELOG.md)
