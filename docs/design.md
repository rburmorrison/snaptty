# snaptty Design Document

## 1. Vision & Goals

`snaptty` is a cross-platform Rust CLI tool that runs a command in a real pseudo-terminal (PTY) and renders both the command and its terminal output into a styled image (PNG or SVG).

It is designed for two primary audiences:

- **Humans**: capturing clean, readable, shareable terminal output for documentation, pull requests, bug reports, tutorials, and social posts—with native-looking window chrome and familiar terminal color themes.
- **Agents & Automation**: producing deterministic, headless, non-hanging visual captures of real command executions without relying on a desktop display server or external browser runtime.

### Key Capabilities

`snaptty` focuses on the following core capabilities:

1. **Command visibility**: displays the command that was run via a synthetic prompt line above the output (customizable and hideable).
2. **Window titles**: renders a titlebar populated automatically from the command or terminal OSC title sequences (customizable and hideable).
3. **Window themes (`--window-theme`)**: selectable window chrome designs—each supporting **light** and **dark** variants—starting with a platform-neutral `generic` frame and expanding to `macos`, `windows` (Windows Terminal), and `linux` (GNOME/Adwaita).
4. **Kitty-compatible color themes (`--theme`)**: separate from window chrome, terminal colors use Kitty's `.conf` theme format, supporting both curated built-in themes and user theme files.
5. **Adaptive vs. fixed sizing**: supports both static dimensions (`--rows`, `--columns`) and bounded auto-shrinking (`--max-rows`, `--max-columns`).
6. **Self-documenting config**: automatically generates a commented `config.toml` in the platform config directory on first run showing every default setting.
7. **Cross-platform clipboard (including WSL)**: native image copy on X11, Wayland, macOS, Windows, and WSL to the primary Windows clipboard.

---

## 2. Core Concepts

### Color Themes vs. Window Themes

`snaptty` separates terminal palette styling from window chrome styling:

- **Color Theme (`--theme`)**: defines the terminal foreground, background, cursor, selection, and 16 ANSI palette colors (`color0`–`color15`) using Kitty's `.conf` format.
- **Window Theme (`--window-theme`)**: defines the window frame geometry, titlebar layout, corner radius, borders, and window control buttons (e.g., traffic lights on macOS, caption buttons on Windows, headerbar controls on Linux).
- **Window Mode (`--window-mode`)**: selects `light`, `dark`, or `auto` (default) for the window theme. In `auto` mode, `snaptty` calculates the relative luminance of the color theme's `background` color and selects the light or dark variant accordingly.

### Built-in Window Themes

Each window theme ships with both a **light** and **dark** variant:

| Name | Style Inspiration | Status |
| --- | --- | --- |
| `generic` (default) | Clean, platform-neutral window frame with a centered titlebar | Milestone 1 |
| `macos` | macOS terminal style (traffic-light controls, centered titlebar) | Milestone 3 |
| `windows` | Windows Terminal style (caption controls on right, flat titlebar/tab strip) | Milestone 3 |
| `linux` | GNOME / Adwaita style (headerbar with Linux window controls) | Milestone 3 |

---

## 3. CLI Specification

### Basic Usage

```bash
snaptty --output example.png -- bat Cargo.toml
snaptty --clipboard -- git status
snaptty -o build.svg -c -- cargo test
git status -s | snaptty -o status.png
```

### Output Target Rules

- `--output` / `-o <PATH>`: write the rendered image to `<PATH>`. The format (`.png` or `.svg`) is inferred from the file extension (with an optional `--format png|svg` override if needed).
- `--clipboard` / `-c`: copy the rendered PNG image to the system clipboard.
- **Constraint**: at least one of `--output` or `--clipboard` **must** be provided (CLI validation error otherwise). Both may be provided together to write the file and copy to the clipboard in a single run.
- **Stdout/Stderr**: `snaptty` stays quiet on `stdout` on success; warnings and errors go to `stderr`.

### Command Execution Flags

| Flag | Default | Description |
| --- | --- | --- |
| `-- <COMMAND...>` | *(required unless stdin is piped)* | Command and arguments executed directly via `argv` (no intermediate shell interpolation). `--` is optional when the command does not start with `-`, though recommended for clarity. Omit when piping pre-captured output via `stdin`. |
| `--shell[=<SHELL>]` | off | Execute a single command string through a system shell (`$SHELL -c` / `sh -c` on Unix; `pwsh`/`cmd` on Windows) instead of direct `argv` execution. Use `--shell=<SHELL>` to specify a shell executable. |
| `--timeout <DURATION>` | `30s` | Maximum execution or stdin read time before aborting (`0` disables the timeout). |
| `--ignore-exit-code` / `--no-ignore-exit-code` | off | Exit `0` even if the executed command exits with a non-zero status (or explicitly propagate it to override `config.toml`). |

**Stdin pipe mode (`cmd | snaptty`)**: When no target command is given and `stdin` is piped or redirected (not a TTY), `snaptty` reads pre-captured terminal output directly from `stdin` instead of spawning a PTY:
- **Prompt & title**: The synthetic prompt line is hidden automatically (passing CLI `--prompt` is rejected; `--no-prompt` is accepted as a no-op). Window titles follow `--title=<TEXT>` → OSC 0/2 → omitted (preserving window chrome).
- **Line endings & sizing**: Bare `\n` newlines are normalized to `\r\n` (emulating PTY `ONLCR` so piped output does not staircase while preserving `\r` progress overwrites), and empty stdin renders an empty terminal (`1` blank row under `--max-rows`, or `N` under `--rows`).
- **Limits & flags**: Reading `stdin` enforces `--timeout` (default `30s`) and the `16 MiB` capture cap; CLI `--shell`, `--ignore-exit-code`, and `--no-ignore-exit-code` are rejected when no command is given (`config.toml`'s `ignore_exit_code` is ignored). If no command is provided and `stdin` is a TTY, `snaptty` exits with a CLI argument error.

**Exit code behavior**: When the executed command exits with a non-zero code (e.g., a failing test or compiler error), `snaptty` **still renders and writes/copies the screenshot**, then exits with the command's exit code (unless `--ignore-exit-code` is passed). If `snaptty` itself fails (invalid arguments, spawn failure, render/I/O error), it exits with a `snaptty` error status and prints the reason to `stderr`.

**Non-interactive safety**: The child process receives EOF on standard input by default so interactive prompts cannot hang scripts or agents indefinitely, backed by the default `30s` `--timeout`.

### Sizing Flags

| Flag | Default | Description |
| --- | --- | --- |
| `--rows <N>` | unset *(CLI-only)* | Fixed output row count override. Pads blank rows if output is shorter; truncates top-down if longer. |
| `--columns <N>` | unset *(CLI-only)* | Fixed column width override. Sets PTY width to `N` and keeps output width fixed at `N`. |
| `--max-rows <N>` | `40` | Upper bound for output rows when `--rows` is unset. Shrinks tightly to actual output rows. |
| `--max-columns <N>` | `100` | Upper bound for columns when `--columns` is unset. Sets PTY width to `N` and shrinks tightly to the widest rendered line. |

**Sizing rules & edge cases**:

1. **CLI-only static sizing**: `--rows` and `--columns` are explicit per-invocation CLI overrides and are intentionally omitted from `config.toml`, which only configures `max_rows` and `max_columns`.
2. **CLI conflicts**: Passing both `--rows` and `--max-rows` (or both `--columns` and `--max-columns`) on the command line is rejected as an argument conflict.
3. **Config precedence**: Passing `--rows` or `--columns` on the CLI switches that dimension to a fixed size for the invocation, ignoring `max_rows` or `max_columns` from `config.toml`.
4. **PTY wrapping**: The PTY is initialized with width `columns` (or `max_columns`), allowing commands like `bat`, `ls`, `git diff`, and `cargo` to wrap and lay out naturally for the target width.
5. **Vertical overflow**: When output exceeds `rows` or `max_rows`, `snaptty` keeps the **first `N` rows** (top-down) and appends a subtle truncation indicator (e.g., `… 14 more lines`, configurable/hideable) rather than scrolling the top of the output away.
6. **Prompt row accounting**: The synthetic command prompt line is laid out separately from the output row budget so `--max-rows 40` always allows up to 40 lines of command output.
7. **Minimum width**: When shrinking horizontally under `--max-columns`, the frame respects a sensible minimum width so the window titlebar controls and title remain legible.

### Prompt & Window Title Flags

| Flag | Default | Description |
| --- | --- | --- |
| `--prompt[=<TEXT>]` / `--no-prompt` | on (`"$ "`) | Show or hide the synthetic command prompt line above output. Passing `--prompt` enables it with the configured/default prefix; `--prompt=<TEXT>` sets a custom prefix. |
| `--title[=<TEXT>]` / `--no-title` | on (`auto`) | Show or hide the window title text. Passing `--title` enables automatic title resolution; `--title=<TEXT>` sets an explicit title. (`--no-title` keeps window chrome unless a borderless theme is chosen.) |

**Automatic title resolution**:
1. Explicit `--title <TEXT>` (highest precedence).
2. Terminal OSC 0 or OSC 2 window title emitted by the running command (if non-empty).
3. Derived from the executed command (e.g., `bat Cargo.toml`).

### Styling, Fonts & Rendering Flags

| Flag | Default | Description |
| --- | --- | --- |
| `--window-theme <NAME>` | `generic` | Window chrome theme (`generic`, `macos`, `windows`, `linux`). |
| `--window-mode <MODE>` | `auto` | Window chrome variant: `auto`, `light`, or `dark`. |
| `--theme <NAME_OR_PATH>` | bundled default | Kitty color theme name or path to a `.conf` file. |
| `--background <SPEC>` / `--no-background` | `transparent` | Outer canvas backdrop (`transparent`, hex color `#RGB`/`#RGBA`/`#RRGGBB`/`#RRGGBBAA`, or CSS `linear-gradient(...)`). `--no-background` resets to `transparent` to override `config.toml`. |
| `--padding <PX>` | `24` | Outer canvas margin around the window (room for drop shadow). |
| `--shadow` / `--no-shadow` | on | Enable or disable the window drop shadow (`--shadow` overrides `config.toml`). |
| `--font <NAME_OR_PATH>` | bundled JetBrains Mono | Font family name or path to a `.ttf`/`.otf` font file. |
| `--font-size <PX>` | `14` | Terminal font size in logical pixels. |
| `--scale <FACTOR>` | `2` | Rasterization scale factor for PNG output (HiDPI / Retina crispness). |

### Configuration & Discovery Flags

| Flag | Description |
| --- | --- |
| `--config <PATH>` | Load configuration from a specific TOML file instead of the default location. |
| `--no-config` | Ignore `config.toml` and skip first-run config creation (useful for deterministic CI/agent runs). |
| `--list-themes` | Print available bundled and discovered Kitty color themes and exit. |
| `--list-window-themes` | Print available window themes and exit. |

---

## 4. Configuration File (`config.toml`)

`snaptty` supports a TOML configuration file that sets user defaults for CLI flags.

### Location

Resolved via standard platform conventions (e.g., using `directories` / `etcetera`):

- **Linux / WSL**: `$XDG_CONFIG_HOME/snaptty/config.toml` (fallback `~/.config/snaptty/config.toml`)
- **macOS**: `$XDG_CONFIG_HOME/snaptty/config.toml` if set, otherwise `~/Library/Application Support/snaptty/config.toml`
- **Windows**: `%APPDATA%\snaptty\config.toml`

### First-Run Auto-Generation

On startup (unless `--no-config` or an explicit `--config` path is passed), if `config.toml` does not exist yet:

1. `snaptty` creates the parent directory and writes a default `config.toml` with **every supported setting commented out**, showing its exact default value and a short inline comment.
2. If the config directory is not writable (e.g., read-only home directory in CI or a sandboxed agent environment), `snaptty` skips creation gracefully without failing the capture.

### Example Generated `config.toml`

```toml
# snaptty configuration file
# Uncomment and edit any setting below to override the built-in default.
# CLI flags always take precedence over values set here.

# Color theme name (bundled or discovered Kitty .conf) or path to a .conf file
# theme = "default-dark"

# Window chrome theme: "generic", "macos", "windows", "linux"
# window_theme = "generic"

# Window chrome variant: "auto" (matches theme luminance), "light", "dark"
# window_mode = "auto"

# Default auto-shrinking bounds (use --rows / --columns on the CLI for fixed sizes)
# max_rows = 40
# max_columns = 100

# Prompt and title display
# prompt = "$ "
# show_prompt = true
# show_title = true

# Typography and canvas styling
# font = "JetBrains Mono"
# font_size = 14
# scale = 2
# background = "transparent"
# padding = 24
# shadow = true

# Command execution safety
# timeout = "30s"
# ignore_exit_code = false
```

### Precedence Order

1. Built-in defaults
2. `config.toml` (auto-discovered or `--config`)
3. CLI flags (highest precedence)

---

## 5. System Architecture

In keeping with the repository's core architectural guideline—**pure logic over ordinary values, with I/O and platform state at the edges**—`snaptty` is structured as a unidirectional pipeline:

```text
[CLI Args + config.toml + Theme File I/O]   (Imperative Edge)
                    │
                    ▼
            ResolvedConfig                   (Pure Value)
                    │
                    ▼
     [PTY Spawn & Byte Capture Edge]        (Imperative Edge)
                    │
                    ▼
     RawCapture { bytes, exit_code }        (Pure Value)
                    │
                    ▼
   ┌─────────────────────────────────┐
   │  VT Parsing & Screen Extraction │      (Pure Core)
   │  Sizing, Shrinking & Truncation │      (Pure Core)
   │  Kitty Theme & Luminance Logic  │      (Pure Core)
   │  Scene & SVG Document Builder   │      (Pure Core)
   └─────────────────────────────────┘
                    │
                    ▼
         RenderedSvg (String)               (Pure Value)
          │                │
          │ (.svg)         │ (.png / --clipboard)
          ▼                ▼
    [File Sink]     [resvg Rasterizer]      (Imperative Edge)
                           │
                           ▼
                [File Sink / Clipboard]     (Imperative Edge)
```

### Module Breakdown

1. **`cli` / `config`**:
   - Uses `clap` for argument parsing and flag conflict validation.
   - Loads/bootstraps `config.toml` via `serde` + `toml`.
   - Merges defaults, config, and CLI overrides into a validated `ResolvedConfig`.

2. **`runner` (PTY Execution & Stdin Capture Edge)**:
   - Uses `portable-pty` for cross-platform PTY allocation (Unix PTYs + Windows ConPTY).
   - Configures environment variables (`TERM=xterm-256color`, `COLORTERM=truecolor`, `PAGER=cat`, `GIT_PAGER=cat`, `GIT_TERMINAL_PROMPT=0`) so CLI tools emit rich ANSI color and formatting without launching interactive pagers.
   - Initializes the PTY to the resolved column width (`columns` or `max_columns`) and resolved row height (`rows` or `max_rows`), while streaming all output bytes cleanly.
   - Disables PTY echo and sends EOF on Unix so interactive stdin prompts do not block, while answering non-blocking terminal capability/color queries (OSC 10/11 from the active theme, DA1/DA2, DSR/CPR) so auto-theming CLIs like `bat` do not stall waiting on `/dev/tty`. Enforces `--timeout` by terminating the child process group/tree when exceeded.
   - Also provides bounded, timeout-enforced `stdin` capture (`16 MiB` cap) when `snaptty` is invoked in stdin pipe mode.
   - Enforces a safety byte cap (`16 MiB`) and captures the raw byte stream and exit status into an ordinary `RawCapture` struct.

3. **`terminal` (Pure Core)**:
   - Feeds `RawCapture.bytes` (or `ONLCR`-normalized piped `stdin` bytes) into an in-memory VT100/ANSI terminal parser (`avt`).
   - Preserves foreground/background colors (default, 16-color indexed, 256-color indexed, 24-bit truecolor), text attributes (bold, dim, italic, underline, strikethrough, inverse), wide characters (CJK / double-width cells), and OSC 0/2 title sequences.
   - Applies sizing rules:
     - Computes occupied bounds (last non-empty row, widest non-empty column).
     - Applies static `rows`/`columns` padding/clipping or `max_rows`/`max_columns` shrinking.
     - Tracks truncated row count when output exceeds the row limit.
     - Prepends the synthetic command prompt line (styled distinctly with the prompt prefix and command text) when enabled.

4. **`theme` (Pure Core + File Discovery Edge)**:
   - Pure parser for Kitty `.conf` theme files:
     - Parses `key value` lines, ignores `#` comments and blank lines, handles hex colors (`#rrggbb`).
     - Supports `foreground`, `background`, `color0`–`color15`, `cursor`, `cursor_text_color`, `selection_foreground`, `selection_background`, and optional chrome accent hints (`active_border_color`, `tab_bar_background`).
     - Ignores unsupported Kitty directives gracefully so real-world Kitty theme files work out of the box without errors.
   - Computes relative luminance (`0.2126 R + 0.7152 G + 0.0722 B` in linear sRGB) of `background` to resolve `--window-mode auto` into `Light` or `Dark`.
   - Theme discovery order for `--theme <value>` (with case-insensitive display-name matching and unambiguous filename-stem/slug fallback):
     1. Direct file path (if `<value>` points to an existing file).
     2. User `snaptty` themes dir (`<config_dir>/snaptty/themes/*.conf`).
     3. User Kitty themes dir (`$KITTY_CONFIG_DIRECTORY/themes`, `$XDG_CONFIG_HOME/kitty/themes`, or `~/.config/kitty/themes`).
     4. Kitty local theme cache (`kitty-themes.zip` in `$KITTY_CACHE_DIRECTORY`, `~/Library/Caches/kitty`, `$XDG_CACHE_HOME/kitty`, or `~/.cache/kitty`).
     5. Built-in `snaptty` themes (`default-dark`, `default-light`).
     6. Bundled verified Kitty theme archive (`resources/themes/kitty-themes.zip`, filtered via `xtask` for AGPL-3.0 license compatibility and parser cleanliness).
   - `--list-themes` groups discovered themes by source with dark/light badges, author/license attribution, and 24-bit color swatches when writing to a terminal (`NO_COLOR` or piped output uses plain text).

5. **`window` (Pure Core)**:
   - Defines window chrome geometry and SVG chrome primitives for each `(WindowTheme, WindowMode)` pair:
     - Titlebar height, padding, corner radius, border stroke, shadow parameters, button icons/positions, and title alignment.
     - Light and dark chrome palettes tuned to complement arbitrary Kitty terminal backgrounds.

6. **`background` (Pure Core)**:
   - Parses `transparent`, hex RGBA colors (`#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`), and CSS `linear-gradient(...)` (angles in `deg`/`rad`/`grad`/`turn` or `to <side/corner>` keywords, plus 2+ stops with optional `%` positions and CSS stop interpolation/monotonic clamping).
   - Projects gradient lines onto the outer canvas using CSS Images Level 3 geometry (including aspect-aware magic-corner directions) and computes uniform canvas dimensions (`frame + 2 * padding`) and optional drop shadow configuration.

7. **`render` (SVG Core + `resvg` Rasterizer Edge)**:
   - **SVG Builder (Pure Core)**:
     - Single source of truth for both `.svg` and `.png` outputs.
     - Emits outer canvas (`background`, `padding`), tightly bounded `sRGB` window drop shadow filter, window chrome, titlebar, terminal viewport, cell backgrounds, text runs, and optional truncation footer.
     - **Run coalescing**: merges adjacent single-width ASCII text cells with identical style attributes into single `<tspan>` elements to keep SVG compact and fast to parse.
     - **Box-drawing & block primitives**: renders all Unicode box-drawing and block characters (`U+2500`–`U+259F`) as cell-grid-aligned SVG `<path>` primitives batched cross-row by rendering mode, color, and opacity to prevent subpixel font gaps and translucent overlap seams.
     - **Standalone SVG text**: emits `<text>` elements by default so `.svg` files remain small and text-selectable.
   - **PNG Rasterizer (Edge)**:
     - Validates `--font` fail-fast without scanning system fonts on SVG-only runs or captures fully covered by the bundled JetBrains Mono and Symbols Nerd Font Mono faces, loading system fallback fonts lazily only when needed.
     - Paints canvas backdrops and drop shadows natively via `tiny-skia` (downsampled 1-channel 3-pass separable box blur) when shadows are enabled, then parses the window SVG with `usvg` and renders via `resvg` scaled by `--scale` (default `2`), encoding with fast PNG compression (`Compression::Fast` + `Filter::Sub`).

8. **`clipboard` (Cross-Platform Edge)**:
   - Pre-flight resolves the active clipboard backend before spawning the child command so headless sessions or missing utilities fail fast.
   - Copies the rendered PNG image directly to the primary system clipboard while preserving alpha transparency:
     - **macOS**: native `NSPasteboard` writer using `NSPasteboardTypePNG` (`objc2-app-kit`).
     - **Windows**: native Win32 clipboard writer (`windows-sys`) publishing both the registered `"PNG"` format (raw PNG bytes for modern apps with transparency) and `CF_DIBV5` (bottom-up BGRA for legacy apps).
     - **Linux (Wayland & X11)**:
       - Pipes PNG bytes to `wl-copy --type image/png` on Wayland or `xclip -selection clipboard -t image/png` on X11/XWayland with `stdout`/`stderr` null-redirected so forked selection daemons persist cleanly after `snaptty` exits without hanging.
       - Returns actionable package installation or display-session diagnostics if missing.
     - **WSL (Windows Subsystem for Linux)**:
       - Detects WSL environments (`WSL_DISTRO_NAME`, `WSL_INTEROP`, or `/proc` kernel metadata containing `microsoft`/`WSL`).
       - Bridges directly to the **Windows primary clipboard** by piping Base64-encoded PNG bytes over `stdin` to `powershell.exe` (or `pwsh.exe`), populating a `System.Windows.Forms.DataObject` with both `"PNG"` and `Bitmap` formats.
       - Falls back to WSLg (`wl-copy`/`xclip`) when Windows interop is disabled or fails at runtime.

---

## 6. Key Technical Risks & Mitigations

| Risk | Impact | Mitigation |
| --- | --- | --- |
| **X11 / Wayland clipboard disappears on exit** | User runs `--clipboard`, command finishes, paste is empty. | Delegate to `wl-copy` / `xclip` (which fork to serve selection requests) with null-redirected `stdout`/`stderr` so `snaptty` exits cleanly; report actionable install hints if missing. |
| **WSL clipboard isolation** | X11/Wayland inside WSL doesn't always sync images or transparency to the Windows host clipboard. | Detect WSL explicitly and write directly to the Windows primary clipboard via `powershell.exe` `DataObject` (`PNG` + `Bitmap`), falling back to WSLg `wl-copy`/`xclip` if interop is disabled or fails. |
| **Color emoji & mixed fallback glyphs in `resvg`** | `resvg`/`usvg` has limited color emoji support and requires explicit font family matching. | Bundle a high-coverage monospace font (JetBrains Mono), enable system fallback in `fontdb`, draw box-drawing/block characters as vector geometry, and document color emoji limitations clearly. |
| **Hanging interactive commands** | Commands waiting on stdin (e.g., `sudo`, pagers, prompts) hang agents/CI. | Close stdin (EOF) by default, set `PAGER=cat` or let PTY sizing/EOF resolve cleanly, and enforce a default `30s` `--timeout`. |
| **Dynamic resizing vs. PTY reflow** | Commands query terminal size at startup, before `snaptty` knows output height. | Pass the resolved dimensions (`columns` × `rows`) to the PTY immediately so wrapping and viewport queries are accurate; all output bytes still stream through and are cropped/shrunk vertically by the VT100 parser after command completion. |
| **Read-only config directories** | First-run `config.toml` creation could fail in sandboxed containers. | Treat config auto-creation as best-effort; log a debug/warning note on failure without aborting screenshot generation. |

---

## 7. Phased Roadmap & Status

Track implementation progress by updating these checklists as milestones are completed.

### Milestone 1 — Core Pipeline & MVP
- [x] CLI argument parsing (`clap`) defining the full v1 CLI surface (`--output`, `--format`, `--clipboard`, `--shell`, `--timeout`, `--ignore-exit-code`, `--rows`, `--columns`, `--max-rows`, `--max-columns`, `--prompt`/`--no-prompt`, `--title`/`--no-title`, `--theme`, `--window-theme`, `--window-mode`, `--background`, `--padding`, `--shadow`/`--no-shadow`, `--font`, `--font-size`, `--scale`, `--config`, `--no-config`, `--list-themes`, `--list-window-themes`).
- [x] First-run auto-generated commented `config.toml` and config merging.
- [x] Cross-platform PTY execution (`portable-pty`), EOF on stdin, non-zero exit code preservation, and `--timeout`.
- [x] Pure VT100/ANSI screen extraction, adaptive shrinking / static sizing, and top-down truncation with indicator.
- [x] Kitty `.conf` parser + bundled default dark and light themes + automatic luminance detection.
- [x] `generic` window theme (light and dark variants).
- [x] Pure SVG builder + `resvg` PNG rasterizer with bundled JetBrains Mono font.

### Milestone 2 — Clipboard & Shell Execution
- [x] `--clipboard` support across macOS, Windows, Linux (X11 & Wayland with persistence), and WSL (Windows primary clipboard bridge).
- [x] Combined `--output` + `--clipboard` workflow.
- [x] `--shell` execution mode for shell pipelines/expansions.

### Milestone 3 — Platform Window Themes & Visual Polish
- [x] `macos`, `windows` (Windows Terminal), and `linux` (GNOME/Adwaita) window themes, each with light and dark variants.
- [x] Curated pack of popular bundled Kitty themes (e.g., Catppuccin, Tokyo Night, Dracula, Gruvbox, Nord, Solarized, One Dark/Light) (`~/.config/kitty/themes` and `kitty-themes.zip` cache discovery + license/parser-verified bundled Kitty themes archive implemented).
- [x] Vector primitives for Unicode box-drawing and block characters (`U+2500`–`U+259F`).
- [x] `--background` solid colors and gradients, `--padding`, `--no-shadow`.
- [x] `--list-themes` and `--list-window-themes` discovery commands.

### Milestone 4 — Future Enhancements (Post-v1)
- [ ] Optional SVG text outlining (`--outline-text`) for 100% font-independent standalone SVGs.
- [x] Stdin pipe mode (`cmd | snaptty`) for pre-captured ANSI output.
- [ ] Structured metadata output (e.g., `--json` for agent workflows reporting dimensions, exit code, truncation, output path).
- [ ] Shell completion generation (`bash`, `zsh`, `fish`, `powershell`).

---

## 8. Verification & Testing Strategy

Because core logic is kept pure over ordinary values, most behavior can be tested quickly and deterministically without spawning processes or touching the clipboard:

- **Unit tests (Pure Core)**:
  - Kitty `.conf` parser (comments, unknown keys, hex colors, invalid syntax).
  - Luminance calculation and `--window-mode auto` light/dark selection.
  - Sizing & shrinking math (`--rows`/`--columns` vs `--max-rows`/`--max-columns`, minimum titlebar width, truncation counts, prompt row separation).
  - Config precedence (`defaults < config.toml < CLI`, including static CLI flags overriding config `max_*`).
  - SVG snapshot tests verifying deterministic XML output for each window theme and light/dark mode.
- **Integration tests (Edges)**:
  - Real PTY command execution (`echo`, ANSI color output, non-zero exit code propagation, `--timeout` termination).
  - First-run `config.toml` creation and read-only directory resilience.
  - End-to-end PNG and SVG file output verification (valid PNG header/dimensions, valid SVG XML).
- **Repository quality gates** (run after every change):
  ```bash
  cargo fmt --all -- --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  ```
