# `snaptty` Styling, Themes & `--json` Reference

## `--background` Specification Grammar

`--background <SPEC>` (and `background` in `config.toml`) accepts three forms:

1. **Transparent**: `transparent` (case-insensitive; also set via `--no-background`).
2. **Solid hex color**: `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA`.
3. **CSS linear gradient**: `linear-gradient([<direction>, ]<stop>, <stop>[, ...])`
   - **Optional direction** (defaults to `to bottom`):
     - Side keywords: `to top`, `to right`, `to bottom`, `to left`
     - Corner keywords: one vertical (`top`/`bottom`) and one horizontal (`left`/`right`) keyword in either order (e.g., `to bottom right`, `to top left`)
     - Angles: `0` (unitless zero allowed) or `<number><unit>` where `<unit>` is `deg`, `rad`, `grad`, or `turn` (case-insensitive, finite, non-zero angles require a unit, no spaces between number and unit)
   - **Color stops**: At least **2** stops, each formatted as `<color>` or `<color> <percent>%` (where `<percent>` is a finite percentage number).
   - **Supported stop colors**: Hex colors (`#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`) or `transparent`. Nested parentheses such as `rgb(...)` or `hsl(...)` are not supported.

---

## Theme Discovery & Matching

### Color Themes (`--theme <NAME_OR_PATH>`)

`snaptty` searches for themes in the following precedence order (first match wins):

1. **Direct file path** (`direct_file`): Any existing file path, or an argument containing `/` / `\` or ending in `.conf`.
2. **`snaptty` user themes directory** (`snaptty_dir`): `<config_dir>/snaptty/themes/*.conf` (e.g. `~/.config/snaptty/themes/`).
3. **Kitty user themes directory** (`kitty_dir`): `$KITTY_CONFIG_DIRECTORY/themes`, `$XDG_CONFIG_HOME/kitty/themes`, or `~/.config/kitty/themes/*.conf`.
4. **Kitty local cache archive** (`kitty_cache`): `kitty-themes.zip` in Kitty's cache directory.
5. **Built-in `snaptty` themes** (`bundled`): `default-dark`, `default-light`.
6. **Bundled Kitty themes archive** (`bundled_kitty`): License-verified Kitty themes compiled into `snaptty` (e.g., `"Tokyo Night"`, `Catppuccin-Latte`, `Dracula`, `"Gruvbox Dark"`).

Within each tier, name matching resolves in order:
1. Exact case-insensitive match on the theme's display name.
2. Unique case-insensitive match on the `.conf` file stem.
3. Unique lowercase hyphenated slug match (e.g., `tokyo-night` matches `"Tokyo Night"`). Ambiguous slug or stem matches return an error.

### Window Chrome Themes (`--window-theme` & `--window-mode`)

| `--window-theme` | Description | Title Alignment | Controls |
| :--- | :--- | :--- | :--- |
| `generic` *(default)* | Clean, platform-neutral window frame | Centered | None |
| `macos` | macOS terminal style with traffic-light controls | Centered | Left |
| `windows` | Windows Terminal style with active tab strip and caption controls | Left tab | Right |
| `linux` | GNOME / Adwaita style headerbar with circular buttons | Centered | Right |
| `teletype` | Tactile matte hardware bezel with recessed screen well and `SNAPTTY` branding | Centered | None |

`--window-mode` accepts `auto` (default — selects `light` or `dark` chrome from the color theme's background luminance), `light`, or `dark`.

---

## Curated Visual Presets

Use `--no-config` with these presets when generating reproducible repository or documentation assets:

```bash
# Dark README / showcase card
snaptty --no-config --window-theme macos --theme "Tokyo Night" \
  --background "linear-gradient(135deg, #1a1b26, #414868)" --padding 28 \
  --json -o card-dark.png -- git status

# Light documentation card
snaptty --no-config --window-theme generic --theme Catppuccin-Latte \
  --background "linear-gradient(135deg, #e6e9ef, #ccd0da)" --padding 24 \
  --json -o card-light.png -- git status

# Clean transparent embed for GitHub issues / PRs
snaptty --no-config --window-theme generic --theme default-dark \
  --no-background --padding 16 \
  --json -o pr-embed.png -- cargo test

# Vibrant social / release announcement card
snaptty --no-config --window-theme macos --theme Dracula \
  --background "linear-gradient(135deg, #667eea, #764ba2)" --padding 32 \
  --json -o social.png -- snaptty --list-window-themes

# Compact font-independent SVG for web docs
snaptty --no-config --outline-text --window-theme generic --theme default-dark \
  --no-background --padding 16 \
  --json -o doc-snippet.svg -- git log --oneline -n 8
```

---

## Structured `--json` Output Schemas

All `--json` commands emit a single compact JSON line terminated with `\n` on `stdout`.

### 1. Capture Metadata (`snaptty --json ...`)

```json
{
  "output": {
    "file": {
      "path": "example.png",
      "format": "png",
      "bytes": 18432,
      "outlined_text": false
    },
    "clipboard": false
  },
  "dimensions": {
    "logical_width": 620.0,
    "logical_height": 340.0,
    "pixel_width": 1240,
    "pixel_height": 680,
    "scale": 2
  },
  "terminal": {
    "columns": 64,
    "output_rows": 2,
    "prompt_rows": 1,
    "total_rows": 3,
    "truncated_rows": 0,
    "title": "git status"
  },
  "style": {
    "theme": "default-dark",
    "window_theme": "generic",
    "window_mode": "dark",
    "font": "JetBrains Mono",
    "font_size": 14
  },
  "capture": {
    "source": "command",
    "exit_code": 0,
    "signal": null,
    "ignored_exit_code": false,
    "process_exit_code": 0
  }
}
```

Field notes:
- `output.file`: `null` on `--clipboard`-only runs. `format` is `"png"` or `"svg"`. `outlined_text` is `true` only when `--outline-text` was applied to an SVG file output.
- `dimensions.pixel_width`, `dimensions.pixel_height`, `dimensions.scale`: `null` on SVG-only runs (unless `--clipboard` also triggered PNG rasterization).
- `terminal.truncated_rows`: Number of output rows omitted past `--rows` or `--max-rows`. Non-zero values mean a `… N more line(s)` truncation footer was rendered.
- `terminal.title`: `null` when `--no-title` / `show_title = false` is set, or in stdin mode without an OSC title sequence.
- `capture.source`: `"command"` or `"stdin"`.
- `capture.exit_code`: Child exit code (`number`), or `null` in `"stdin"` mode or when terminated by a signal.
- `capture.signal`: Terminating signal name (`string` or `null`).
- `capture.process_exit_code`: Actual exit code returned by `snaptty` (`0` for stdin, `0` when `--ignore-exit-code` is set, otherwise child/signal exit code).

### 2. Theme Listing (`snaptty --list-themes --json`)

```json
{
  "themes": [
    {
      "name": "Tokyo Night",
      "source": "bundled_kitty",
      "path": null,
      "mode": "dark",
      "author": "Enkia",
      "license": "MIT",
      "preview": {
        "background": "#1a1b26",
        "foreground": "#c0caf5",
        "accents": ["#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff"]
      }
    }
  ]
}
```

- `source`: One of `"direct_file"`, `"snaptty_dir"`, `"kitty_dir"`, `"kitty_cache"`, `"bundled"`, `"bundled_kitty"`.
- `path`: Filesystem path for on-disk sources; `null` for `"bundled"` and `"bundled_kitty"`.
- `mode`: `"light"`, `"dark"`, or `null`.
- `preview.accents`: Six `#rrggbb` hex strings corresponding to ANSI `color1`–`color6`.

### 3. Window Theme Listing (`snaptty --list-window-themes --json`)

```json
{
  "window_themes": [
    {
      "name": "generic",
      "description": "Clean, platform-neutral window frame",
      "available": true
    }
  ]
}
```
