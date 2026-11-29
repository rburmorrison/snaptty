# AGENTS.md

snaptty is a CLI tool that creates styled screenshots from CLI commands.

## Repository Rules

- Update `THIRD_PARTY_NOTICES.md` with upstream attribution and required license text whenever adding, updating, or removing bundled third-party assets (such as color themes or fonts).
- Regenerate `resources/themes/kitty-themes.zip` and `THIRD_PARTY_THEMES.md` with `cargo run -p xtask -- sync-kitty-themes --archive <ZIP> --commit <SHA>` from a pinned `kovidgoyal/kitty-themes` commit instead of editing them by hand.
- Update `skills/snaptty/` (`SKILL.md` and `references/`) whenever CLI flags, defaults, `config.toml` keys, or `--json` output schemas change.
- Add, remove, and upgrade dependencies with `cargo add`, `cargo remove`, and `cargo update`, not by hand-editing manifests or lockfiles.
- Keep core logic and decisions pure over ordinary values, with I/O and state changes at the edges.
- Prefer concrete named types and explicit variants over positional tuples, untyped maps, or magic strings, and use full-word domain names (with units where they matter).
- Break dense or nested expressions into named intermediate variables so each step is clear in review.
- Separate distinct logical stages inside functions with blank lines.
- Comment only non-obvious constraints, ordering, or surprises instead of narrating what the code already says, and update stale comments when behavior changes.
- Document public and cross-module items with a concise brief, adding `# Errors`, `# Panics`, and `# Safety` sections only when applicable. Omit empty contract sections, redundant prose across levels, and `# Examples` unless they materially clarify use.
- Use `anyhow` for error handling and propagation, writing `anyhow::Result` fully qualified and attaching `.context` or `.with_context` to non-obvious errors.

## Verification

```bash
# After any change
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
