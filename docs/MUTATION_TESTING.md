# Mutation testing (`cargo-mutants`)

Scoped mutation testing covers critical repair logic under `src/json.rs`, `json_util.rs`, `repairer_base.rs`, `format_detection.rs`, and `pattern.rs`. Configuration: [`.cargo/mutants.toml`](../.cargo/mutants.toml).

## Prerequisites

```bash
cargo install cargo-mutants
```

**Disk:** default runs copy the tree into `/tmp` and need several GB free. If builds fail with `No space left on device`, free space (`cargo clean`) or use **in-place** mode (see below).

## Recommended commands

**Single file, in-place, library unit tests only** (works on tight disks; do not combine with `-j`):

```bash
cargo mutants --no-config --in-place -f 'src/repairer_base.rs' -- --lib
cargo mutants --no-config --in-place -f 'src/format_detection.rs' -- --lib
```

**Full scoped run** (when disk allows; uses `.cargo/mutants.toml`):

```bash
cargo mutants --in-place -f 'src/repairer_base.rs' -f 'src/format_detection.rs' -f 'src/pattern.rs' -- --lib
```

Output is written under `mutants.out/` (gitignored) unless `--in-place` is used.

## Interpreting results

| Result | Meaning |
|--------|---------|
| **caught** | A test failed — good coverage for that mutant |
| **missed** | No test failed — add a regression test (see `mutation_guard_*` in `format_detection.rs`) |
| **unviable** | Mutant did not compile or could not run |
| **FAILED baseline** | Fix build/tests before trusting the run |

If a run aborts mid **in-place** session, restore touched sources from git:

```bash
git checkout -- src/
```

## Status (2026-12-02)

- `src/repairer_base.rs`: 27 mutants — **24 caught**, 3 unviable, **0 missed** (`--in-place`, `--lib`)
- `src/format_detection.rs`: 115 mutants — **113 caught**, 2 unviable, **0 missed** (was 44 missed; killed via `mutation_guard_*` tests + removal of provably dead/equivalent code)
- `src/pattern.rs`: 98 mutants — **74 caught**, 1 unviable, **0 actionable missed**, 18 timeouts (loop-counter hang mutants, e.g. `+=`→`*=`); the 5 missed were killed by `proof_*` formalmethods harnesses + a char-based `prev_char_is_word` rewrite + whitespace chars (`\t`, `\n`, `\r`, `U+00A0`, `U+2003`) added to the proof alphabet
- Remaining: `json.rs`, `json_util.rs` (largest files — longest runs)

Note: `proof_*` tests (formalmethods bounded proofs) count as mutation guards — a violated assertion reports `Violated` and fails the test.
