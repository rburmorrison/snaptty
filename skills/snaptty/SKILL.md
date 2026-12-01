---
name: snaptty
description: Create styled PNG and SVG terminal screenshots of CLI commands or piped ANSI output using snaptty. Use when asked to screenshot, capture, or render terminal/CLI output for docs, READMEs, PRs, slides, bug reports, or the clipboard.
license: AGPL-3.0-or-later
compatibility: Requires the snaptty CLI binary on PATH (install with `cargo install --locked snaptty`). Linux clipboard support requires `wl-copy` (Wayland) or `xclip` (X11).
metadata:
  repository: https://github.com/rburmorrison/snaptty
---

# snaptty

`snaptty` executes CLI commands in a real pseudo-terminal (PTY) or reads piped ANSI output from stdin and renders styled PNG and SVG screenshots.

## Preflight

Check whether `snaptty` is available before capturing:

```bash
snaptty --version
```

- If `snaptty` is missing and you are **not** inside the `snaptty` repository, inform the user and offer to install it with `cargo install --locked snaptty` (ask before installing).
- If you are working inside the `snaptty` source repository itself, you may invoke `cargo run -- ...` if `snaptty` is not on `PATH`.

## Core Workflow

1. **Choose the input mode**:
   - **Direct PTY execution (preferred)**: `snaptty [options] -- <command> [args...]`
     Running inside a PTY gives child commands a real terminal, preserving automatic ANSI colors, rendering a synthetic `$ <command>` prompt line, and deriving the window title automatically.
   - **Shell execution**: `snaptty [options] --shell -- "<command string>"`
     Use `--shell` when the command relies on shell pipes (`|`), redirections, globs, `&&`, or environment variable expansion.
   - **Piped stdin**: `<command> | snaptty [options]`
     Use when post-processing output or capturing pre-recorded ANSI bytes. Pass `--color=always` (or `FORCE_COLOR=1` / `CLICOLOR_FORCE=1`) to upstream commands so color survives piping, and pass `--title="..."` if you want a window header (stdin mode omits the prompt line and leaves the title unset unless OSC title sequences are present).

2. **Choose the configuration policy**:
   - **Ad-hoc user screenshots**: Omit `--no-config` so `snaptty` respects the user's `config.toml` preferences, overriding only the flags the user asked to change.
   - **Reproducible or repo-committed assets** (READMEs, documentation, CI, theme comparisons): Pass `--no-config` together with explicit styling flags (`--theme`, `--window-theme`, `--background`, `--padding`, etc.) so results do not depend on local machine config.

3. **Choose the output target and format**:
   - Provide at least one of `-o <PATH>` / `--output <PATH>` or `-c` / `--clipboard` (both can be combined).
   - **PNG (`.png`)**: Best for READMEs, PR comments, GitHub issues, slides, chat, and clipboard (`--scale 2` HiDPI by default).
   - **SVG (`.svg`)**: Pass `--outline-text` for portable web/docs SVGs that render identically without `JetBrains Mono` or Nerd Fonts installed locally. Omit `--outline-text` only when selectable `<text>` elements are specifically desired.

4. **Capture with `--json` and verify**:
   - Always pass `--json` on capture runs to emit compact single-line metadata on stdout without interfering with image files or clipboard output.
   - Check the returned JSON:
     - `terminal.truncated_rows`: If `> 0`, output was cut off with a `… N more lines` footer — increase `--max-rows` or `--rows`, or narrow the command output (e.g., `-n 15`).
     - `terminal.columns` and `terminal.total_rows`: Confirm line count and width look balanced.
     - `dimensions`: Confirm logical and physical pixel dimensions fit the destination.
     - `capture.exit_code` and `capture.signal`: Confirm whether the target command succeeded as expected.
   - When a PNG file was written and you have image-viewing capability, inspect the rendered PNG directly to check for awkward line wrapping, truncation, clipped glyphs, low contrast, or cramped padding. Adjust `--max-columns`, `--max-rows`, `--rows`/`--columns`, `--theme`, `--padding`, or `--background` and re-capture if needed.

## Common Recipes

```bash
# Basic PNG capture with JSON metadata
snaptty --json -o status.png -- git status

# Copy a screenshot directly to the system clipboard
snaptty --clipboard --json -- ls -la

# Reproducible README/docs PNG (independent of local config.toml)
snaptty --no-config --window-theme macos --theme "Tokyo Night" \
  --background "linear-gradient(135deg, #1a1b26, #414868)" \
  --max-rows 20 --json -o docs/example.png -- cargo test

# Portable font-independent SVG for documentation
snaptty --no-config --outline-text --json -o output.svg -- git status

# Shell pipeline (single quoted command string after --shell --)
snaptty --shell --json -o pipeline.png -- "git log --oneline --color=always -n 8 | nl -ba"

# Piped ANSI output with explicit window title
git log --oneline --color=always -n 10 | snaptty --title="Recent Commits" --json -o log.png

# Capture an intentional command failure (e.g. bug report or test failure)
snaptty --ignore-exit-code --json -o failure.png -- cargo test failing_case
```

## Styling & Composition Guidance

- **Discover themes dynamically** rather than guessing exact names:
  ```bash
  snaptty --list-themes --json
  snaptty --list-window-themes --json
  ```
- **Window chrome**: `--window-theme` supports `generic` (default, centered title, no buttons), `macos` (traffic lights), `windows` (tab strip and caption controls), `linux` (GNOME/Adwaita headerbar), and `teletype` (tactile matte hardware bezel with recessed screen well and `SNAPTTY` branding).
- **Light/dark pairing**: `--window-mode auto` (the default) automatically selects light or dark window chrome to match the color theme's background luminance; force a variant with `--window-mode light` or `--window-mode dark`.
- **Prompt and title hygiene**:
  - Use `--no-prompt` when the command string is noisy or already shown in surrounding prose.
  - Customize the prompt prefix with `--prompt="> "` or `--prompt="$ "`.
  - Override noisy or overly long commands in the titlebar with `--title="Build Output"`, or omit the titlebar text with `--no-title`.
- **Curated starting presets**:
  - **Dark README card**: `--no-config --window-theme macos --theme "Tokyo Night" --background "linear-gradient(135deg, #1a1b26, #414868)" --padding 28`
  - **Light docs card**: `--no-config --window-theme generic --theme Catppuccin-Latte --background "linear-gradient(135deg, #e6e9ef, #ccd0da)" --padding 24`
  - **Clean PR/issue embed**: `--no-config --window-theme generic --theme default-dark --no-background --padding 16`
  - See [references/styling-and-json.md](references/styling-and-json.md) for additional presets and `linear-gradient(...)` syntax rules.

## CLI Pitfalls & Safety Guardrails

- **`=` is required for optional-value flags**: `--title=<TEXT>`, `--prompt=<TEXT>`, and `--shell=<SHELL>` require `=`. Writing `--title "My Title"` without `=` causes `"My Title"` to be parsed as the target command. Always write `--title="My Title"`, `--prompt="> "`, and `--shell=/bin/zsh`.
- **`--shell` takes one string**: Pass a single shell command string (`--shell -- "cmd1 | cmd2"`). Multiple trailing arguments fail.
- **Always use `--` before the target command** so target flags (such as `--output`, `--theme`, or `-c`) never collide with `snaptty` flags.
- **Piped stdin restrictions**: In stdin mode (no target command), `--shell`, `--prompt`, `--ignore-exit-code`, and `--no-ignore-exit-code` are rejected.
- **Non-zero exit codes**: `snaptty` still renders and writes the screenshot when the target command exits non-zero, then exits with the child's exit code unless `--ignore-exit-code` is passed.
- **Secret hygiene**: Never screenshot `.env` files, API tokens, credentials, private keys, or sensitive host paths without redacting or filtering first.
- **Safe execution**: Prefer read-only commands or `--dry-run` flags over mutating commands. Avoid long-running servers or interactive TUIs that hang until `--timeout` (default `30s`; raise `--timeout 2m` for legitimate slow builds/tests).

## References

- Read [references/cli-reference.md](references/cli-reference.md) when you need the complete CLI flag table, value constraints, flag conflicts, `config.toml` keys/paths, or platform clipboard requirements.
- Read [references/styling-and-json.md](references/styling-and-json.md) when authoring `linear-gradient(...)` backdrops, checking theme resolution precedence, picking curated visual presets, or parsing `--json` schemas.
