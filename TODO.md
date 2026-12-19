# TODO

## Recently Completed ✅

### YAML de-corruption + convergence (2026-12-04)
- [x] **Corruption fixes** — comments/list items no longer colon-injected; `- name: api` no longer double-dashed (hidden for months: `contains("name: John")` matches inside `- - name: John`); `---` separators no longer become `- --`; `FixListFormatting` no longer flattens items to col 0
- [x] **Convergence** — `FixIndentationStrategy` stack now pops on dedent (monotonic growth broke the fixpoint invariant; caught by the formal-invariants suite); `AdvancedIndentationStrategy` deleted (second indent model fighting the first)
- [x] **Bare-key + list colon** — `list\n- a` → `list:\n- a` via `AddMissingColons` lookahead
- [x] 7 YAML regression tests (`src/yaml.rs` tests module); scorecard damage now repairs to sensible YAML; idempotent
- [x] Tests 707 → **714**; `cargo test` green; clippy 0 warnings; docs/CHANGELOG synced. Findings → MEMORY.md § YAML de-corruption

### `Cow<'a, str>` strategy returns (2026-12-04)
- [x] **`RepairStrategy::apply` → `Result<Cow<'a, str>>`** (public `traits` module — CHANGELOG notes the signature change): `Cow::Borrowed` on no-change fast paths (zero allocation), `Cow::Owned` otherwise; all **65 strategy impls** across 9 modules swept; `GenericRepairer` scopes the borrow and reassigns only on change
- [x] **Honest A/B** (quiet host, back-to-back): RSS parity 29.7MB = 29.7MB — remaining copies are helper-internal; helper-level `Cow` parked as unmeasurable (~50MB memcpy ≈ 5ms)
- [x] 707 tests green; clippy 0 warnings; SPEC trait contract + CHANGELOG + MEMORY ([[CowStrategyReturns]]) synced

### `StripTrailingContentStrategy` byte-span rewrite (2026-12-04)
- [x] Dropped the last `Vec<char>` in the JSON pipeline (4 bytes/char) — byte scan + span copy; `closing_bracket_ends_json(&str, byte)` signature
- [x] A/B on 5.5MB damaged JSON (release, quiet host): peak RSS 54.1MB → **29.7MB (−45%)**; wall parity within noise (~0.30s both)
- [x] 5 direct regression tests for the strategy (string-bracket/escape/Unicode/stray-closer/idempotence semantics)
- [x] Tests 702 → **707**; `cargo test` green; clippy 0 warnings

### Format-fidelity audit: all claimed formats repair well (2026-12-04)
- [x] **`tests/format_fidelity.rs`** — damage → repair → validate scorecard for all 10 text formats (single-pass), replacing the throwaway audit probe
- [x] **TOML multi-line no-op fix** — strategies were whole-content `^...$` anchors that bailed on every real document; `apply_per_line` driver + `fix_toml_bare_keys` + `[server`→`[server]` + quote-aware `,]`→`]` + validator `[`-line `]` check + missing-quotes guard for bare-legal values (numbers/bools/arrays/inline tables)
- [x] **XML closer ladder** — typo'd closers rewritten in place (`</childn>`→`</child>`), missing closers inserted before the matching deeper closer, orphans dropped, truncation appends innermost-first (was: blind append-after-`</root>` → invalid output)
- [x] **CSV** — unterminated quotes closed at EOL, `FixRaggedRowsStrategy` aligns rows to header column count, `AddHeadersStrategy` digit-heuristic only (plain headers survive)
- [x] **Markdown** — unclosed code fences now closed; fence priority 72 (after FixBoldItalic 75) so balance-`*` appends don't corrupt the closing fence
- [x] **Obsolete weakness-comments updated** in `tests/damage_scenarios.rs` (TOML quotes now work; `version = 0.1.0` correctly quoted as a 3-part string)
- [x] Tests 691 → **702**; `cargo test` green; clippy 0 warnings. Findings → MEMORY.md § Format-fidelity audit

### Function-quality audit: correctness + footprint (2026-12-04)
- [x] **`add_missing_quotes` key-slice bug** — pre-colon whitespace leaked INSIDE the quoted key: `{ key : 1}` → `{"key ": 1}` (valid JSON, silently corrupted key). `match_key_rest` now returns `(key_start, key_end_word, colon)`; caller emits word chars only. Regression test added.
- [x] **`replace_word_any` \b at UTF-8 continuation bytes** — byte-level boundary check fired between `é` and `True` (`"caféTrue"` → `"cafétrue"`); regex \b under Unicode \w does not. Both boundaries now use the Unicode-aware helpers (`prev_char_is_word`, `word_char_len_at`); `is_word_char_byte` deleted (0 callers). Tests updated (`€true` still matches — symbol ≠ word char).
- [x] **Footprint micro-fixes** — `String::with_capacity` in `StripTrailingContent`/`StripJsComments` (was uncapped `String::new()` + per-char realloc); `fix_trailing_commas` gains a `contains(',')` gate (skips 2 full copies on comma-free input).
- [x] Tests 689 → **691** (294 unit); `cargo test` green; clippy 0 warnings. Findings + anti-patterns harvested to MEMORY.md (§ Function-quality audit).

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
- [x] ~~**`StripTrailingContentStrategy` byte-scan rewrite`~~ — **done 2026-12-04**: RSS −45% (54.1MB → 29.7MB on 5.5MB damaged JSON)
- [x] ~~**Borrow-on-unchanged strategy returns**~~ — **done at trait level 2026-12-04**: `RepairStrategy::apply` now returns `Result<Cow<'a, str>>`; no-change fast paths return `Cow::Borrowed` (zero allocation). Helper-level `Cow` (`pattern.rs` helpers, `fix_trailing_commas` upfront copy) **deliberately parked**: measured ~50MB memcpy ≈ 5ms with RSS parity on a 5.5MB input — revisit only if large-input footprint becomes a real requirement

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
