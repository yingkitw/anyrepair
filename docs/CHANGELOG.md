# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.15] - 2026-12-04

### Added
- **Format-fidelity suite** (`tests/format_fidelity.rs`, 11 tests) — every claimed format must repair its canonical damage to validator-valid output in one pass
- **TOML multi-line repair** — strategies now run per line (were whole-content no-ops on real documents); bare-key quoting (`FixBareKeysStrategy`), truncated table headers (`[server` → `[server]`), quote-aware trailing array comma removal; validator rejects `[`-lines without `]`
- **XML closer ladder** — typo'd closers rewritten in place (`</childn>` → `</child>`), missing closers inserted at the correct position, orphan closers dropped (was: blind append after `</root>` → invalid output)
- **CSV repair** — unterminated quotes closed at EOL (`FixRaggedRowsStrategy` aligns rows to header column count); header detection no longer prepends synthetic headers to plain-text headers
- **Markdown unclosed code fences** are now closed; `FixBoldItalic` balance-appends ordered before fence closing

- **YAML bare-key + trailing-list colon** — `list\n- a` → `list:\n- a` (the sequence becomes the mapping value); 7 YAML regression tests (`src/yaml.rs` tests module)

### Fixed
- **JSON `add_missing_quotes`** — pre-colon whitespace no longer leaks inside quoted keys (`{ key : 1}` → `{"key": 1}`, was `{"key ": 1}`)
- **`replace_word_any` \b semantics** — word boundaries now Unicode-aware (`caféTrue` is no longer mangled); `is_word_char_byte` removed
- **YAML corruption fixes** — comments no longer colon-injected (`# note text` stayed `#: note text`), list items no longer colon-injected (`- a b` stayed `- a: b`), `- name: api` list items no longer double-dashed (`- - name: api`), document separators `---` no longer rewritten as list items (`- --`), `FixListFormattingStrategy` no longer flattens all list items to column 0
- **YAML convergence** — `FixIndentationStrategy` indent stack now pops on dedent (was monotonic +2 growth → every repair pass re-indented deeper, non-convergent; caught by the formal-invariants suite); `AdvancedIndentationStrategy` deleted as a redundant second indentation model



### Changed
- **`RepairStrategy::apply` signature** (public `traits` module): now returns `Result<Cow<'a, str>>` — `Cow::Borrowed(content)` when a strategy makes no change (zero allocation), `Cow::Owned` otherwise. `GenericRepairer` reassigns only on change. Trait-level no-op copies eliminated; RSS parity on large inputs (remaining copies are helper-internal ~50MB memcpy ≈ 5ms — helper-level `Cow` deliberately parked, see MEMORY.md)
- **`StripTrailingContentStrategy`** rewritten to byte-span scanning (no `Vec<char>`): 5.5MB damaged JSON peak RSS 54.1MB → 29.7MB (−45%), wall parity under noise (quiet-host back-to-back: ~0.30s both)
- **714 tests** (was 689); clippy 0 warnings

## [0.2.14] - 2025-12-04

### Added
- **formalmethods bounded proofs** — `formalmethods` 0.2.2 dev-dependency; `proof::verify` in `src/pattern.rs` (7), `src/format_detection.rs` (1), `tests/proof_pipeline.rs` (3). Replaces Kani (`src/proofs.rs`, `cargo kani`, `cfg(kani)` lint)
- **MCP content cap** — `MCP_MAX_CONTENT_BYTES` (16 MiB) on repair/validate tools

### Changed
- **689 tests** (was 684): proof harness + MCP oversize regression test
- Docs aligned: 8 binary formats, formal validation tiers, test inventory

## [0.2.13] - 2026-12-02

### Added
- **WebP repair** — `WebpRepairer` (`image.rs`): corrupted `RIFF`/`WEBP` tag case repair, RIFF size-field recompute, chunk-size clamping for truncated chunks; opaque payloads preserved byte-for-byte
- **FLAC repair** — `FlacRepairer` (`audio.rs`): `fLaC` signature case repair, truncated metadata-block length clamping with is-last flag fix; valid files and foreign data pass through unchanged
- **Binary format detection** — `webp` (RIFF+WEBP, incl. case-variant at 0.8) and `flac` (`fLaC` exact + case-variant); `BINARY_FORMATS` now 8 entries, single-sourced in `binary_detection.rs`
- **Public API** — `WebpRepairer`/`FlacRepairer` re-exports; `--format WEBP` case-insensitive via `normalize_format`
- CLI `repair-binary` help text and `cargo run --example binary_repair` WebP/FLAC demos
- **651 tests** (was 602): 16 unit (WebP/FLAC/detection), 10 binary integration, 9 comprehensive; round-trip, idempotency, corruption, and never-panics coverage

### Formal validation (2026-12-01)

- **Formal-invariants suite** (`tests/formal_invariants.rs`, 14 tests): bounded exhaustive verification over 16-symbol alphabets (all formats ≤ len 3, JSON ≤ len 4), exhaustive single-fault binary corruption (all positions × {0x00, 0xFF, 0x41} per fixture), exhaustive single-deletion damage model, FLAC/RIFF tiny-input idempotency sweeps, and proptest convergence/determinism laws
- **Kani proofs** (`src/proofs.rs`, `cargo kani`) for bounded pipeline checks (superseded in 0.2.14 by `formalmethods::proof`)
- **Miri UB checks** clean over the byte-manipulation modules; formal suite passes with `-C overflow-checks=on` in release
- **Invariant violations found and fixed** (8):
  1. `json::StripTrailingContentStrategy` kept appending structural chars after the JSON end → unbalanced output, non-idempotent
  2. `json::fix_trailing_commas` stripped one comma per pass (",,}" ping-pong) → now convergent
  3. `json::fix_trailing_dots` missed end-of-input dots → landed one pass late
  4. `json::AddMissingBraces` wrapped brace-bearing garbage into unbalanced output; bumped above content-level fixes so structure precedes content
  5. `json::ExtractJsonFromProse` counted prose words in **bytes** — any single 3-byte CJK char counted as prose → now char-counted
  6. `toml::AddTableHeadersStrategy` re-added `[root]` every pass; `csv::AddHeadersStrategy` re-added `column_1` forever (divergent growth); `csv::FixMissingQuotes` re-wrapped already-quoted lines — all now guarded idempotent
  7. `diff::FixMissingFileHeaders` layered headers/hunks across passes (now one pass) and `DiffValidator` accepted non-newline-terminated diffs the repairer fixes
  8. Binary validators aligned with repairers: WAV now walks chunks and requires the mandatory `fmt ` chunk; WebP requires full chunk accounting; MP3 rejects overrunning ID3 sizes and tag-only files without frame sync; XML tag walker now recognizes closing tags and skips declarations (was rewriting closers forever — unbounded growth)

### Changed
- `lib.rs` re-exports `binary_detection::BINARY_FORMATS` instead of duplicating the list (single source of truth)

## [0.2.12] - 2026-11-13

### Added
- **Crate-first docs hub** — `docs/index.html` (crates.io / docs.rs positioning), `docs/INDEX.md` companion index
- **Scoped mutation testing** — `.cargo/mutants.toml`, `docs/MUTATION_TESTING.md` playbook, `mutation_guard_*` unit tests for format-detection heuristics (`repairer_base`: 0 missed mutants)

### Changed
- **JSON hot-path performance** — byte-oriented `&[u8]` scanning via shared helpers in `pattern.rs`, substring fast paths, reduced allocations; ~19% faster on malformed-input paths, valid-input paths unchanged
- **Structural dedup** — macro-generated text-format dispatch in `lib.rs` (constructor/validator/explain paths in one place)
- **Documentation resync** — README, SPEC, ARCHITECTURE, `docs/*`
- Test count **578 → 602** (unit 217 → 241)

## [0.2.11] - 2026-08-18

### Added
- **Binary media repair** — PNG, JPEG, WAV, MP3, MP4, MOV via new `BinaryRepair`/`BinaryValidator` traits (`image.rs`, `audio.rs`, `video.rs`, `binary_traits.rs`)
- **Binary format detection** — magic-byte auto-detection: `detect_binary_format()`, `BINARY_FORMATS`
- **CLI `repair-binary`** — `anyrepair repair-binary <file> [--format <fmt>] [--dry-run]`
- **Real-world corpus tests** — `tests/corpus_tests.rs` with LLM/API damage samples; binary media suites (`binary_tests.rs`, `binary_comprehensive_tests.rs`)

### Removed
- **`strict` feature** — optional `serde_json` dependency dropped; heuristic JSON validation remains
- **All runtime dependencies** — `regex`, `thiserror`, `clap`, and `clap_complete` removed; pure standard library (`std::error::Error` implemented by hand, hand-rolled CLI arg parser)
- **`completions` subcommand** — dropped together with `clap_complete`

### Changed
- Test count **578**; documentation resynced (README, SPEC, ARCHITECTURE, TODO)

## [0.2.9] - 2026-07-20

### Added
- **`detect_format_with_confidence`** / **`DetectionResult`** — format detection with heuristic confidence scores
- **Docker** — multi-stage `Dockerfile` and `.dockerignore` for CLI + MCP server images
- Integration tests for smart-quote normalization, boolean variants, and prose extraction

### Fixed
- **MCP server version** — `anyrepair-mcp` now reports `env!("CARGO_PKG_VERSION")` instead of a stale hardcoded string

### Changed
- Documentation synced for v0.2.9 (README, TODO, SPEC); test count **450**

## [0.2.8] - 2026-07-04

### Added
- CLI flags: `--diff`, `--dry-run`, `--json`, `--min-confidence`, `--explain`, `--color`
- `anyrepair completions <shell>` via `clap_complete`
- JSON LLM strategies: smart quotes, boolean variants, prose/preamble extraction
- Optional `strict` feature (`serde_json`) for full JSON validation
- Golden master tests and properties/env integration suite

## [0.2.7] - 2026-06-21

### Added
- **Auto-detect properties & env** — `format_detection.rs` now recognizes `.properties` and `.env` files via `is_properties_like()` and `is_env_like()` heuristics
- **Criterion benchmarks** — `benches/repair_benchmarks.rs` covers all 10 formats, format detection, and 1000-item JSON throughput

### Fixed
- **XML validator** — Content with `=` (e.g., `<math>1+1=2</math>`) no longer falsely flagged as invalid
- **XML entity corruption** — `FixInvalidCharactersStrategy` now preserves existing `&entity;` references instead of double-escaping them
- **CSV destructive replacement** — `FixMissingCommasStrategy` no longer replaces every space with a comma; only comma-joins whitespace-separated tokens on lines without existing commas

### Changed
- **Zero compiler warnings** — Removed 3 dead functions from `json_util.rs`, fixed 7 unnecessary `mut` in `fuzz_tests.rs`, pruned 3 dead regex fields
- Removed unused sample config `anyrepair.toml` (not wired into code)
- Updated `README.md`, `SPEC.md`, and `docs/ARCHITECTURE.md` to reflect 353 tests and 10-format auto-detection

## [0.2.6] - 2026-06-20

### Added
- **Properties (`.properties`) and Environment (`.env`) repair** via `key_value.rs` module, bringing total supported formats to 10
- **`json_util` module** — JSON validation, escaping, and MCP request/response helpers implemented without external serde dependencies
- **Heuristic validators** for XML, TOML, CSV, and YAML using pure-Rust structural checks instead of parser crates
- MCP tools auto-registered for all 10 formats (12 total MCP tools)

### Changed
- **Minimal runtime dependency footprint** — reduced to `regex`, `thiserror`, and `clap` only
- Heavily pruned transitive dependency tree by removing `serde`, `serde_json`, `serde_yaml`, `quick-xml`, `toml`, `csv`, and `ini` crates
- Removed unused dev-dependencies (`serde_json`, `tempfile`)
- Updated MCP server and integration tests to use the new `json_util` helpers
- Consolidated INI repair with properties/env logic via `key_value.rs`; removed dedicated `ini` crate dependency
- KISS/DRY/SoC refactoring — centralized format registry and unified CLI (`repair --format`)

### Performance
- Reduced binary size and compile times through elimination of heavy serde/XML/TOML/CSV parser crates
- Estimated 10–15% faster format detection via early-return heuristics

## [0.2.4] - 2026-05-26

### Removed
- Bot-authored [PR #1](https://github.com/yingkitw/anyrepair/pull/1) is not on `main`.

## [0.2.2] - 2026-03-18

### Changed
- Removed unused dependencies: pulldown-cmark and anyhow
- Enhanced README with GitHub star badge and feedback invitation
- Cleaned up whitespace in various source files for improved readability

### Fixed
- Refactored code for consistency and clarity across multiple modules

## [0.2.1] - 2026-02-18

### Added
- Python-compatible API with `jsonrepair()` function and `JsonRepair` class
- Diff/Unified diff format support

### Changed
- Improved JSON repair with better handling of edge cases

## [0.2.0] - 2026-02-11

### Added
- Centralized format registry with single source of truth for format→repairer/validator mapping
- Format detection module for clean separation of concerns

### Changed
- KISS/DRY/SoC refactoring - unified CLI: replaced 8 per-format subcommands with single `repair --format` command
- Removed unused dependencies: tokio, futures, rayon, chrono
- Removed BaseRepairer trait and standalone apply_strategies (dead code elimination)
- Updated description to emphasize structured data repair with format auto-detection

### Performance
- Eliminated ~400 lines of duplicated code through centralized dispatch logic

## [0.1.10] - 2026-01-31

### Added
- Comprehensive CLI examples and usage documentation
- Python-compatible API documentation
- Enterprise feature documentation

### Changed
- Updated rmcp dependency from 0.8 to 0.14 for improved MCP functionality
- Enhanced README with detailed examples for batch processing, validation rules, and streaming
- Updated test statistics to 326+ test cases with detailed breakdown

## [0.1.9] - 2025-11-24

### Added
- Diff/Unified diff format support

### Changed
- Updated rmcp dependency from 0.1 to 0.8
- Consolidated documentation in INDEX.md for better organization

### Removed
- Outdated documentation files (FOLDER_STRUCTURE.md, OPTIMIZATION.md, SIMPLIFICATION_SUMMARY.md, etc.)

## [0.1.8] - 2025-11-15

### Added
- Enhanced markdown repair strategies
- Improved CSV validation

### Changed
- Better error messages for format detection failures

## [0.1.7] - 2025-11-10

### Added
- Enhanced documentation for all formats
- Improved test coverage for edge cases

### Changed
- Optimized regex patterns for better performance
- Improved format detection accuracy

## [0.1.6] - 2025-11-05

### Added
- Initial streaming support for large files
- Custom rules framework

### Changed
- Improved confidence scoring algorithms

## [0.1.5] - 2025-10-26

### Added

#### Enterprise Features
- **Advanced Analytics Module** (`analytics.rs`)
  - Repair success metrics tracking
  - Performance monitoring with detailed timing
  - Format-specific metrics
  - Success rate calculation
  - Thread-safe operation with Arc<Mutex<>>

- **Batch Processing Module** (`batch_processor.rs`)
  - Multi-format batch file processing
  - Directory processing (recursive and single-level)
  - File filtering by extension
  - Automatic format detection per file
  - Detailed per-file results with timing
  - Integrated analytics tracking

- **Validation Rules Module** (`validation_rules.rs`)
  - Custom validation rules engine
  - Multiple rule types (Regex, Length, Format, Custom)
  - Rule management (add, remove, enable/disable)
  - Flexible validation against multiple rules
  - Detailed violation reporting

- **Audit Logging Module** (`audit_log.rs`)
  - Comprehensive audit logging for compliance
  - Event tracking (repairs, validations, batch operations, config changes)
  - Detailed entries with RFC3339 timestamps
  - Optional file persistence for compliance
  - Query capabilities (filter by type or actor)
  - JSON format for easy parsing

#### Confidence Scoring
- **Advanced Confidence Scorer** (`confidence_scorer.rs`)
  - Improved confidence scoring algorithms for all formats
  - Component-based scoring (structure, completeness, syntax, format)
  - Weighted average calculation
  - Format-specific scoring optimizations
  - JSON: Structure validation, completeness check, syntax validation
  - YAML: Indentation analysis, key-value detection, document structure
  - XML: Tag structure validation, proper nesting checks
  - Markdown: Header patterns, code blocks, link syntax
  - CSV: Delimiter consistency, column count validation
  - TOML: Section headers, key-value pairs, proper structure

#### Documentation
- Comprehensive enterprise features documentation (`docs/enterprise_features.md`)
- Implementation summary with detailed feature descriptions (`IMPLEMENTATION_SUMMARY.md`)
- Enhanced README with enterprise features and usage examples
- Updated ARCHITECTURE.md with enterprise modules
- CHANGELOG.md for version history

#### Metadata
- Updated Cargo.toml with crates.io publication metadata
- Added homepage and documentation links
- Enhanced description and keywords
- Version bump to 0.1.5

### Changed
- Improved confidence scoring across all repairers
- Enhanced README with enterprise features section
- Updated Cargo.toml metadata for better discoverability
- Improved JSON repair with better quote escaping
- Enhanced JSONL format support

### Fixed
- Fixed operator precedence in trailing content detection
- Improved handling of stray backticks in JSON
- Better support for JSONL (JSON Lines) format
- Fixed idempotency issues in repair operations

### Technical Improvements
- Added chrono dependency for RFC3339 timestamps
- Improved thread safety with Arc<Mutex<>> patterns
- Better error handling across all modules
- Optimized performance with caching strategies

## [0.1.4] - 2025-10-25

### Added
- Improved JSON repair with unescaped quote handling
- Better trailing content detection
- Support for JSONL format

### Fixed
- Fixed stray backticks in JSON files
- Improved quote escaping in string values
- Better handling of special characters

## [0.1.3] - 2025-10-24

### Added
- Plugin system with external strategy loading
- Custom repair rules configuration
- Plugin discovery and management
- Extended repair configuration

### Fixed
- Improved plugin integration
- Better error handling in plugin loading

## [0.1.2] - 2025-10-23

### Added
- Parallel strategy application
- Performance monitoring
- Memory optimization with caching
- Advanced repair strategies

### Fixed
- Regex caching for better performance
- Improved strategy ordering

## [0.1.1] - 2025-10-22

### Added
- Multi-format support (JSON, YAML, XML, TOML, CSV, INI, Markdown)
- Format auto-detection
- CLI tool with multiple subcommands
- Configuration management
- Custom repair rules

### Fixed
- Initial bug fixes and stability improvements

## [0.1.0] - 2025-10-21

### Added
- Initial release
- JSON repair functionality
- YAML repair functionality
- Markdown repair functionality
- Basic CLI interface
- Comprehensive test suite

[0.2.15]: https://github.com/yingkitw/anyrepair/compare/v0.2.14...v0.2.15
[0.2.14]: https://github.com/yingkitw/anyrepair/compare/v0.2.13...v0.2.14
[0.2.13]: https://github.com/yingkitw/anyrepair/compare/v0.2.12...v0.2.13
[0.2.12]: https://github.com/yingkitw/anyrepair/compare/v0.2.11...v0.2.12
[0.2.11]: https://github.com/yingkitw/anyrepair/compare/v0.2.9...v0.2.11
[0.2.9]: https://github.com/yingkitw/anyrepair/compare/v0.2.8...v0.2.9
[0.2.8]: https://github.com/yingkitw/anyrepair/compare/v0.2.7...v0.2.8
[0.2.7]: https://github.com/yingkitw/anyrepair/compare/v0.2.6...v0.2.7
[0.2.6]: https://github.com/yingkitw/anyrepair/compare/v0.2.4...v0.2.6
[0.2.4]: https://github.com/yingkitw/anyrepair/compare/v0.2.2...v0.2.4
[0.2.2]: https://github.com/yingkitw/anyrepair/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/yingkitw/anyrepair/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/yingkitw/anyrepair/compare/v0.1.10...v0.2.0
[0.1.10]: https://github.com/yingkitw/anyrepair/compare/v0.1.9...v0.1.10
[0.1.9]: https://github.com/yingkitw/anyrepair/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/yingkitw/anyrepair/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/yingkitw/anyrepair/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/yingkitw/anyrepair/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/yingkitw/anyrepair/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/yingkitw/anyrepair/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/yingkitw/anyrepair/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/yingkitw/anyrepair/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/yingkitw/anyrepair/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/yingkitw/anyrepair/releases/tag/v0.1.0
