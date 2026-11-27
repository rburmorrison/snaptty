# AGENTS.md

snaptty is a CLI tool that creates styled screenshots from CLI commands.

## Repository Rules

- Read `docs/design.md` before starting any task, and update its implementation status as work progresses.
- Add, remove, and upgrade dependencies with `cargo add`, `cargo remove`, and `cargo update`, not by hand-editing manifests or lockfiles.
- Keep core logic and decisions pure over ordinary values, with I/O and state changes at the edges.
- Use descriptive, full-word names from the problem domain (including units where they matter) instead of abbreviations, and prefer concrete named types and explicit variants over positional tuples, untyped maps, magic strings, or catch-all types.
- Break dense logic into named intermediate variables and short, named stage helpers so each step explains what the data represents instead of packing multiple concepts into a few lines.
- Separate distinct logical stages with blank lines. Comment only non-obvious constraints, ordering, or surprises rather than what the code already says, and update stale comments when behavior changes.
- Document public and cross-module items with a concise brief, adding `# Errors`, `# Panics`, and `# Safety` sections only when applicable. Omit empty contract sections, redundant prose across levels, and `# Examples` unless they materially clarify use.

## Verification

```bash
# After any change
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```
