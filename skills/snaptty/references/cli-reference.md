# `snaptty` CLI & Configuration Reference

## Command Invocation Syntax

```text
snaptty [OPTIONS] [--] [COMMAND...]
<upstream-command> | snaptty [OPTIONS]
```

- **Target command (`[COMMAND...]`)**: Executed directly inside a pseudo-terminal without shell interpolation unless `--shell` is passed. Always prefer placing `--` before the command so target flags never collide with `snaptty` options.
- **Piped stdin**: Omit `[COMMAND...]` when stdin is piped/redirected to read pre-captured terminal bytes.

---

## CLI Flags by Group

> **Important syntax rule:** Flags marked **`=` required for value** (`--shell`, `--prompt`, `--title`) use `require_equals = true`. You can pass them bare (`--title`) or with `=` (`--title="Build"`), **never** space-separated (`--title "Build"` parses `"Build"` as the target command).

### Output

| Flag | Value / Syntax | Default | Conflicts & Notes |
| :--- | :--- | :--- | :--- |
| `-o`, `--output <PATH>` | `.png` or `.svg` file path | `—` | At least one of `--output` or `--clipboard` is required; creates parent directories automatically |
| `--format <FORMAT>` | `png` \| `svg` | Inferred from `--output` | Case-insensitive `.png`/`.svg` inference; requires `--output` |
| `-c`, `--clipboard` | Boolean flag | `false` | Copies rendered PNG to the system clipboard; can be combined with `--output` |
| `--clipboard-timeout <DURATION>` | `humantime` duration (`60s`, `2m`, `500ms`) or `0` | `60s` | Maximum wait time for subprocess clipboard helpers (WSL PowerShell, `wl-copy`, `xclip`); `0` disables timeout. Requires `--clipboard` |
| `--json` | Boolean flag | `false` | Prints compact single-line JSON metadata to stdout; also valid with `--list-themes` and `--list-window-themes` |

### Command Execution

| Flag | Value / Syntax | Default | Conflicts & Notes |
| :--- | :--- | :--- | :--- |
| `--shell` / `--shell=<SHELL>` | Optional path (`=` required for value) | Direct `argv` execution | Runs a **single** command string through the default or specified shell; fails if `--shell=` is empty, multiple tokens are passed, or stdin mode is used |
| `--timeout <DURATION>` | `humantime` duration (`30s`, `2m`, `500ms`) or `0` | `30s` | Maximum execution or stdin read time before aborting (`0` disables timeout). Captured stream is also capped at `16 MiB` (`DEFAULT_MAX_CAPTURE_BYTES`) |
| `--ignore-exit-code` | Boolean flag | `false` | Exit `0` even if the child command exits non-zero. Conflicts with `--no-ignore-exit-code` and stdin mode |
| `--no-ignore-exit-code` | Boolean flag | `—` | Propagate child non-zero exit code (overrides `config.toml`). Conflicts with `--ignore-exit-code` and stdin mode |

### Sizing

| Flag | Value / Syntax | Default | Conflicts & Notes |
| :--- | :--- | :--- | :--- |
| `--rows <ROWS>` | Non-zero `u16` | `—` | Fixed output row count (pads short output with blank rows, truncates overflow). Conflicts with `--max-rows` |
| `--columns <COLUMNS>` | Non-zero `u16` | `—` | Fixed column width. Conflicts with `--max-columns` |
| `--max-rows <ROWS>` | Non-zero `u16` | `40` | Upper bound for auto-shrinking output rows; overflow adds `… N more line(s)`. Conflicts with `--rows` |
| `--max-columns <COLUMNS>` | Non-zero `u16` | `100` | Upper bound for auto-shrinking column width. Conflicts with `--columns` |

### Prompt & Title

| Flag | Value / Syntax | Default | Conflicts & Notes |
| :--- | :--- | :--- | :--- |
| `--prompt` / `--prompt=<TEXT>` | Optional string (`=` required for value) | Shown (`"$ "`) | Shows synthetic command prompt line (`--prompt=` sets empty prefix). Conflicts with `--no-prompt` and stdin mode |
| `--no-prompt` | Boolean flag | `—` | Hides the synthetic command prompt line. Conflicts with `--prompt` |
| `--title` / `--title=<TEXT>` | Optional string (`=` required for value) | Shown (`auto`) | Bare `--title` uses automatic title (OSC 0/2 sequence or command string); `--title=<TEXT>` sets explicit text. Conflicts with `--no-title` |
| `--no-title` | Boolean flag | `—` | Hides the window title text. Conflicts with `--title` |

### Styling & Rendering

| Flag | Value / Syntax | Default | Conflicts & Notes |
| :--- | :--- | :--- | :--- |
| `--window-theme <NAME>` | `generic` \| `macos` \| `windows` \| `linux` \| `teletype` | `generic` | Window chrome frame style |
| `--window-mode <MODE>` | `auto` \| `light` \| `dark` | `auto` | `auto` derives light/dark chrome from theme background luminance |
| `--theme <NAME_OR_PATH>` | Theme name or `.conf` path | `default-dark` | Cannot be empty or whitespace |
| `--background <SPEC>` | `transparent`, hex color, or `linear-gradient(...)` | `transparent` | Outer canvas backdrop. Conflicts with `--no-background` |
| `--no-background` | Boolean flag | `—` | Use transparent backdrop (overrides `config.toml`). Conflicts with `--background` |
| `--padding <PX>` | `u32` (logical pixels, `0` allowed) | `24` | Outer canvas margin around the window |
| `--shadow` | Boolean flag | `true` | Enable window drop shadow (overrides `config.toml`). Conflicts with `--no-shadow` |
| `--no-shadow` | Boolean flag | `—` | Disable window drop shadow. Conflicts with `--shadow` |
| `--font <NAME_OR_PATH>` | Font family name or `.ttf`/`.otf` path | `JetBrains Mono` | `JetBrains Mono` (Regular, Bold, Italic, BoldItalic) and `Symbols Nerd Font Mono` are bundled; cannot be empty |
| `--font-size <PX>` | Non-zero `u16` (logical pixels) | `14` | Terminal font size |
| `--scale <FACTOR>` | Non-zero `u8` | `2` | Rasterization scale factor for PNG output |
| `--outline-text` | Boolean flag | `false` | Convert SVG `<text>` glyphs into vector `<path>` elements for font-independent SVGs. Conflicts with `--no-outline-text` |
| `--no-outline-text` | Boolean flag | `—` | Keep SVG text as `<text>` elements (overrides `config.toml`). Conflicts with `--outline-text` |

### Configuration & Discovery

| Flag | Value / Syntax | Default | Conflicts & Notes |
| :--- | :--- | :--- | :--- |
| `--config <PATH>` | Path to TOML file | Platform default | Errors if file does not exist or has invalid TOML/unknown keys. Conflicts with `--no-config` |
| `--no-config` | Boolean flag | `—` | Ignore `config.toml` and skip first-run default template creation. Conflicts with `--config` |
| `--list-themes` | Boolean flag | `false` | Print bundled and discovered Kitty color themes and exit. Cannot combine with `--list-window-themes`, capture flags, or a target command (`--json` is allowed) |
| `--list-window-themes` | Boolean flag | `false` | Print built-in window themes and exit. Cannot combine with `--list-themes`, capture flags, or a target command (`--json` is allowed) |
| `--completions <SHELL>` | `bash` \| `zsh` \| `fish` \| `powershell` | `—` | Print shell completion script and exit. Exclusive: cannot combine with any other argument |

---

## `config.toml` Reference

### Resolution & First-Run Behavior

- **Unix default path**: `$XDG_CONFIG_HOME/snaptty/config.toml` when `$XDG_CONFIG_HOME` is set to an absolute path; otherwise `<platform_config_dir>/snaptty/config.toml` (typically `~/.config/snaptty/config.toml` on Linux and `~/Library/Application Support/snaptty/config.toml` on macOS).
- **Windows default path**: `%APPDATA%\snaptty\config.toml`.
- On first run with default config resolution, `snaptty` creates a commented template `config.toml` if missing (unless `--no-config` or `--config <PATH>` is passed).
- CLI flags always override `config.toml`.
- Parsing uses strict `deny_unknown_fields`: unknown keys fail validation. In particular, **`rows` and `columns` are CLI-only** — `config.toml` only supports `max_rows` and `max_columns`.

### Supported `config.toml` Keys

| Key | Type | Built-in Default |
| :--- | :--- | :--- |
| `theme` | string | `"default-dark"` |
| `window_theme` | `"generic"` \| `"macos"` \| `"windows"` \| `"linux"` \| `"teletype"` | `"generic"` |
| `window_mode` | `"auto"` \| `"light"` \| `"dark"` | `"auto"` |
| `max_rows` | non-zero integer (`u16`) | `40` |
| `max_columns` | non-zero integer (`u16`) | `100` |
| `prompt` | string | `"$ "` |
| `show_prompt` | boolean | `true` |
| `show_title` | boolean | `true` |
| `font` | string | `"JetBrains Mono"` |
| `font_size` | non-zero integer (`u16`) | `14` |
| `scale` | non-zero integer (`u8`) | `2` |
| `background` | string (`BackgroundSpec`) | `"transparent"` |
| `padding` | non-negative integer (`u32`) | `24` |
| `shadow` | boolean | `true` |
| `outline_text` | boolean | `false` |
| `timeout` | duration string (`"30s"`, `"0"`) | `"30s"` |
| `clipboard_timeout` | duration string (`"60s"`, `"0"`) | `"60s"` |
| `ignore_exit_code` | boolean | `false` |

---

## Clipboard Backend Requirements

- **macOS**: Built-in native pasteboard support (`NSPasteboard`).
- **Windows**: Built-in Win32 clipboard support.
- **WSL**: Uses bundled PowerShell helper script.
- **Linux**: Requires `wl-copy` (Wayland) or `xclip` (X11) installed on `PATH`.
- Subprocess-based backends (WSL PowerShell bridge and Linux `wl-copy`/`xclip`) default to a `60s` timeout, configurable via `--clipboard-timeout` or `clipboard_timeout` in `config.toml` (`"0"` disables).
