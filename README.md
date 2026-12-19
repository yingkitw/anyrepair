# AnyRepair

[![GitHub stars](https://img.shields.io/github/stars/yingkitw/anyrepair?style=social)](https://github.com/yingkitw/anyrepair)

A Rust crate for repairing malformed structured data across **10 text formats** (JSON, YAML, Markdown, XML, TOML, CSV, INI, Diff, Java properties, and `.env`) and **8 binary media formats** (PNG, JPEG, WebP, WAV, MP3, FLAC, MP4, MOV).

## Quick Start

### Installation

```toml
[dependencies]
anyrepair = "0.2.15"
```

### Basic Usage

```rust
use anyrepair::repair;

// Auto-detect format and repair
let malformed = r#"{"name": "John", age: 30,}"#;
let repaired = repair(malformed)?;
println!("{}", repaired); // {"name": "John", "age": 30}
```

### CLI

```bash
# Install
cargo install anyrepair

# Auto-detect and repair
anyrepair repair input.json

# Format-specific repair
anyrepair repair input.json --format json
anyrepair repair input.yaml --format yaml
anyrepair repair config.ini --format ini
anyrepair repair app.properties --format properties
anyrepair repair .env --format env

# Show confidence score
anyrepair repair input.json --format json --confidence

# Preview changes as a diff (no output written)
anyrepair repair input.json --format json --diff --dry-run

# Dry-run without writing output
anyrepair repair input.json --format json --dry-run

# Machine-readable JSON output for CI
anyrepair repair input.json --format json --json --dry-run

# Require minimum confidence (exit with error if below threshold)
anyrepair repair input.json --format json --min-confidence 0.8

# Show which repair strategies were applied
anyrepair repair input.json --format json --explain --dry-run

# Batch process multiple files
anyrepair batch --input ./data --output ./repaired --recursive

# Stream large files
anyrepair stream --input large_file.json --output repaired.json --format json

# Repair binary/media files
anyrepair repair-binary damaged.png --output fixed.png
anyrepair repair-binary video.mp4 --format mp4 --dry-run
anyrepair repair-binary corrupted.wav --output fixed.wav

# Validation without repair
anyrepair validate --input input.json --format json
```

### Docker

```bash
docker build -t anyrepair .
docker run --rm -i anyrepair repair --format json <<'EOF'
{"name": "John", age: 30,}
EOF

# MCP server
docker run --rm -i anyrepair anyrepair-mcp
```

## What's New

### v0.2.15

- **formalmethods proofs** — Kani removed; `tests/proof_pipeline.rs` + `proof_*` harnesses (`formalmethods` 0.2.2)
- **MCP** — 16 MiB `content` cap; **714 tests**

### v0.2.13

- **WebP repair** — RIFF container fixes: corrupted `RIFF`/`WEBP` tags, RIFF size field, chunk-size clamping (`WebpRepairer`)
- **FLAC repair** — `fLaC` signature case repair, truncated metadata-block length clamping (`FlacRepairer`)
- **Binary format detection** — magic-bytes auto-detection now covers 8 media formats
- **API**: `BINARY_FORMATS` gains `webp` + `flac`; `WebpRepairer`/`FlacRepairer` re-exported
- **714 tests**, all passing

### Formal validation (2026-12-01)

Machine-checked invariants (`tests/formal_invariants.rs`, `tests/proof_pipeline.rs`, `proof::*` in library tests via `formalmethods::proof`; no Kani) — see SPEC.md
"Formal validation" for the full contract:
- **Found and fixed 8 real bugs**, including two divergent (unbounded-growth) repairs: XML closer-rewriting and CSV header rows that grew on every pass
- Methods: bounded exhaustive verification, single-fault/single-deletion completeness, proptest laws, formalmethods finite-domain proofs (`proof::verify`), Miri UB checks, overflow-checked release run

### v0.2.10–v0.2.12

- **Media file repair** — PNG, JPEG, WAV, MP3, MP4, MOV binary repair via `BinaryRepair` trait
- **Binary format detection** — magic bytes auto-detection for 6 media formats with confidence scores
- **CLI `repair-binary` subcommand** — `anyrepair repair-binary <file> [--format png] [--dry-run]`
- **API**: `repair_binary()`, `repair_binary_with_format()`, `create_binary_repairer()`, `detect_binary_format()`
- **602 tests**, all passing

### v0.2.9

- **`detect_format_with_confidence`** — format detection returns a confidence score (`DetectionResult`)
- **Docker image** — multi-stage `Dockerfile` for CLI and MCP binaries
- **MCP version** — `anyrepair-mcp` reports `CARGO_PKG_VERSION` (no more stale hardcoded version)
- Integration tests for smart quotes, boolean variants, and prose extraction
- **450 tests**, all passing

### v0.2.8

- CLI: `--diff`, `--dry-run`, `--json`, `--min-confidence`, `--explain`, `--color`
- LLM JSON strategies: smart quotes, boolean variants (`yes`/`no`/`on`/`off`), prose/preamble extraction
- Golden master + properties/env integration tests

### v0.2.7

- **Auto-detect properties & env** — `detect_format()` now recognizes `.properties` and `.env` files
- **Heuristic validator fixes** — XML / CSV edge cases
- **Criterion benchmarks** — All 10 formats + format detection + large-document throughput

### v0.2.6

- **Minimal dependencies** and **`json_util`** without serde
- Heuristic validators for XML, TOML, CSV, and YAML

### v0.2.0–0.2.5 (highlights)

- Properties/`.env` formats, centralized registry, Python-compatible `jsonrepair()`, MCP, streaming

See [CHANGELOG.md](docs/CHANGELOG.md) for full version history.

## Why AnyRepair?

Structured data from LLMs, APIs, or manual editing is often malformed. AnyRepair fixes common issues:

- **JSON**: Missing quotes, trailing commas, syntax errors
- **YAML**: Indentation, missing colons
- **Markdown**: Headers, links, fences
- **XML / TOML / CSV / INI / Diff**: Format-specific repairs
- **Properties / `.env`**: Key=value lines, sections, escaping

**Key features:**

- Auto-detects format for all 10 text formats + 8 binary media formats
- Deterministic heuristic repairs (no network, no ML)
- Zero runtime dependencies (pure standard library)
- MCP server for Claude and other MCP clients
- Streaming for large files
- Binary media repair (PNG, JPEG, WebP, WAV, MP3, FLAC, MP4, MOV)
- Python-compatible JSON API
- 714 tests (`cargo test`), including formal-invariants and `formalmethods` proof harnesses

## Dependencies

| Kind | Crates |
|------|--------|
| **Runtime** | _(none — pure standard library)_ |
| **Dev** | `criterion`, `proptest`, `formalmethods` |

Parsing, validation, and error handling are implemented entirely with the Rust standard library — no runtime crate dependencies.

## Usage Examples

### Multi-Format Auto-Detection

```rust
use anyrepair::repair;

let json = repair(r#"{"key": value,}"#)?;
let yaml = repair("name: John\nage: 30")?;
let markdown = repair("# Header\n[link](url")?;
```

### Explicit key-value formats

```rust
use anyrepair::repair_with_format;

let props = repair_with_format("db.url jdbc:postgresql://localhost", "properties")?;
let env = repair_with_format("API_KEY = secret", "env")?;
```

### Python-Compatible JSON API

```rust
use anyrepair::jsonrepair;

let repaired = jsonrepair(r#"{"name": "John", age: 30,}"#)?;

// Or through the generic repairer API:
use anyrepair::{create_repairer, traits::Repair};

let mut jr = create_repairer("json")?;
let repaired = jr.repair(r#"{name: "John"}"#)?;
```

### Format-Specific Repairers

```rust
use anyrepair::{create_repairer, repair_with_format, traits::Repair};

let mut repairer = create_repairer("json")?;
let repaired = repairer.repair(malformed_json)?;
let confidence = repairer.confidence(&repaired);

let repaired = repair_with_format(malformed_yaml, "yaml")?;
```

### Streaming Large Files

```rust
use anyrepair::StreamingRepair;
use std::fs::File;
use std::io::BufReader;

let input = BufReader::new(File::open("large_file.json")?);
let mut output = File::create("repaired.json")?;

let processor = StreamingRepair::with_buffer_size(65536);
processor.process(input, &mut output, "json")?;
```

### Binary Media Repair

```rust
use anyrepair::repair_binary;

// Auto-detect and repair
let repaired = repair_binary(&damaged_png_bytes)?;

// Explicit format
use anyrepair::repair_binary_with_format;
let repaired = repair_binary_with_format(&damaged_mp4_bytes, "mp4")?;

// Using the BinaryRepair trait
use anyrepair::{create_binary_repairer, BinaryRepair};
let mut repairer = create_binary_repairer("png")?;
let repaired = repairer.repair(&damaged_png_bytes)?;
let confidence = repairer.confidence(&damaged_png_bytes);
```

### MCP Server Integration

```bash
cargo install anyrepair
anyrepair-mcp
```

**`claude_desktop_config.json`:**

```json
{
  "mcpServers": {
    "anyrepair": {
      "command": "anyrepair-mcp"
    }
  }
}
```

**Tools:** `repair`, `repair_json`, `repair_yaml`, `repair_markdown`, `repair_xml`, `repair_toml`, `repair_csv`, `repair_ini`, `repair_diff`, `repair_properties`, `repair_env`, `validate`.

See [MCP_SERVER.md](docs/MCP_SERVER.md) for setup details.

## Supported Formats

| Format | Common issues fixed | Auto-detect |
|--------|---------------------|-------------|
| **JSON** | Quotes, commas, booleans/null | Yes |
| **YAML** | Indentation, colons, lists | Yes |
| **Markdown** | Headers, links, fences | Yes |
| **XML** | Tags, attributes, entities | Yes |
| **TOML** | Quotes, arrays, tables | Yes |
| **CSV** | Quoting, commas | Yes |
| **INI** | Sections, `=` signs | Yes |
| **Diff** | Hunk headers, line prefixes | Yes |
| **Properties** | `key=value`, escaping, continuations | Yes |
| **Env** | `KEY=value`, comments, quoting | Yes |
| **PNG** | Chunk CRC, missing IEND, corrupted signature | Yes |
| **JPEG** | Missing SOI/EOI, trailing garbage, entropy data | Yes |
| **WebP** | RIFF/WEBP tags, RIFF size, chunk sizes | Yes |
| **WAV** | RIFF/WAVE tags, chunk sizes, truncated data | Yes |
| **MP3** | ID3v2 headers, frame sync, trailing nulls | Yes |
| **FLAC** | `fLaC` signature, metadata block lengths | Yes |
| **MP4** | Box sizes, missing ftyp, truncated mdat | Yes |
| **MOV** | Box sizes, missing ftyp, QuickTime brand | Yes |

## Performance

- Strategy pipeline with priority ordering
- Release profile optimized for size (`opt-level = "z"`, LTO, strip)
- Streaming for files larger than RAM
- Fewer transitive dependencies for faster builds and smaller binaries

```bash
cargo build --release
cargo build --profile dist   # distribution profile in Cargo.toml
```

## Testing

```bash
cargo test          # all suites, including formal-invariants + proof_pipeline
```

| Suite | Tests |
|-------|------:|
| Library / modules | 306 |
| Binary (CLI handlers) | 20 |
| CLI | 15 |
| Integration | 21 |
| Binary integration | 33 |
| Binary comprehensive | 74 |
| Diff | 35 |
| Fuzz (proptest) | 34 |
| Formal invariants | 14 |
| Proof pipeline (`formalmethods`) | 3 |
| Streaming | 26 |
| Properties/env | 25 |
| Golden master | 26 |
| Corpus | 17 |
| Damage + complex damage + complex streaming | 54 |
| Format fidelity (damage → repair → validate) | 11 |
| **Total** | **714** |

See [TEST_SUMMARY.md](docs/TEST_SUMMARY.md) for more detail.

## Comparison

| Feature | AnyRepair | json-repair-rs | json5 | Python jsonrepair |
|---------|-----------|----------------|-------|-------------------|
| **Multi-format** | 18 formats (10 text + 8 media) | JSON only | JSON only | JSON only |
| **Auto-detection** | 18 formats | No | No | No |
| **Media repair** | PNG, JPEG, WebP, WAV, MP3, FLAC, MP4, MOV | No | No | No |
| **Lean deps** | 0 runtime crates | Varies | Varies | N/A |
| **MCP** | Yes (12 tools) | No | No | No |
| **Streaming** | Yes | No | No | No |
| **Python JSON API** | Compatible | No | No | Native |
| **Language** | Rust | Rust | Rust | Python |

## Documentation

| Doc | Description |
|-----|-------------|
| [ARCHITECTURE.md](ARCHITECTURE.md) | System design |
| [SPEC.md](SPEC.md) | Technical specification |
| [TODO.md](TODO.md) | Roadmap |
| [TROUBLESHOOTING.md](TROUBLESHOOTING.md) | Common failures and fixes |
| [AGENTS.md](AGENTS.md) | Development loop and workflow |
| [MEMORY.md](MEMORY.md) | Institutional knowledge and patterns |
| [docs/CHANGELOG.md](docs/CHANGELOG.md) | Version history |
| [docs/MCP_SERVER.md](docs/MCP_SERVER.md) | MCP integration |
| [docs/TEST_SUMMARY.md](docs/TEST_SUMMARY.md) | Test breakdown |
| [docs/index.html](docs/index.html) | HTML docs hub (crate + links) |
| [docs/INDEX.md](docs/INDEX.md) | Documentation index |

**Links:** [GitHub Issues](https://github.com/yingkitw/anyrepair/issues) · [crates.io](https://crates.io/crates/anyrepair) · [docs.rs](https://docs.rs/anyrepair)

## Examples

```bash
cargo run --example mcp_multi_format
```

See [examples/](examples/) and [examples/README.md](examples/README.md).

## Roadmap

See [TODO.md](TODO.md) for planned work (WebM/MKV, Protobuf, CLI polish, web/API, format-preserving repairs, and more).

## License

Apache-2.0

## Repository

**If AnyRepair helps you, consider starring the repo on GitHub** — it helps others find the project.

https://github.com/yingkitw/anyrepair
