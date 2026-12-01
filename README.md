# snaptty

`snaptty` is a cross-platform CLI tool that runs commands in a real pseudo-terminal (or reads piped stdin) and renders styled PNG and SVG screenshots.

## Installation

```bash
cargo install snaptty
```

Or use `--locked` to build with the tested `Cargo.lock` dependency versions:

```bash
cargo install --locked snaptty
```

> **Clipboard note:** `--clipboard` works out of the box on macOS, Windows, and WSL. On Linux, it uses `wl-copy` (Wayland) or `xclip` (X11).

## Quick Start

```bash
# Capture a command to a PNG file
snaptty --output status.png -- git status

# Copy a screenshot directly to the system clipboard
snaptty --clipboard -- ls -la

# Customize the color theme, window chrome, and backdrop
snaptty --theme "Tokyo Night" --window-theme macos --background "linear-gradient(135deg, #1a1b26, #414868)" --output tests.png -- cargo test

# Render piped ANSI output as a font-independent outlined SVG with JSON metadata
git log --oneline --color=always -n 10 | snaptty --title="Recent Commits" --outline-text --json --output log.svg

# List available color themes
snaptty --list-themes
```

## Shell Completions

Generate static shell completions with `snaptty --completions <SHELL>` for Bash, Zsh, Fish, or PowerShell.

<details>
<summary>Bash</summary>

```bash
mkdir -p ~/.local/share/bash-completion/completions
snaptty --completions bash > ~/.local/share/bash-completion/completions/snaptty
```

Restart your shell (or `source` the file directly, or add `eval "$(snaptty --completions bash)"` to `~/.bashrc`).

</details>

<details>
<summary>Zsh</summary>

```bash
mkdir -p ~/.zfunc
snaptty --completions zsh > ~/.zfunc/_snaptty
```

Ensure `fpath=(~/.zfunc $fpath)` appears before `autoload -Uz compinit && compinit` in `~/.zshrc`, then restart your shell.

</details>

<details>
<summary>Fish</summary>

```bash
mkdir -p ~/.config/fish/completions
snaptty --completions fish > ~/.config/fish/completions/snaptty.fish
```

Fish loads completions from this directory automatically.

</details>

<details>
<summary>PowerShell</summary>

Add completions directly to your `$PROFILE` (or load dynamically on startup):

```powershell
snaptty --completions powershell >> $PROFILE
# Or evaluate dynamically in $PROFILE:
# snaptty --completions powershell | Out-String | Invoke-Expression
```

Restart PowerShell for the updated `$PROFILE` to take effect.

</details>

## Agent Skill

Install the `snaptty` skill for AI coding agents via [skills](https://skills.sh):

```bash
npx skills add rburmorrison/snaptty
```

## Themes

`snaptty` separates window chrome (`--window-theme`) from Kitty-compatible terminal color palettes (`--theme`), automatically matching light or dark window chrome to the color theme background.

### `generic` + Tokyo Night

```bash
snaptty --window-theme generic --theme "Tokyo Night" --background "linear-gradient(135deg, #667eea, #764ba2)" --max-rows 14 --output theme-generic-tokyo-night.png -- snaptty --list-themes
```

![generic window theme with Tokyo Night color theme](https://raw.githubusercontent.com/rburmorrison/snaptty/main/docs/images/theme-generic-tokyo-night.png)

### `macos` + Catppuccin-Latte

```bash
snaptty --window-theme macos --theme Catppuccin-Latte --background "linear-gradient(135deg, #667eea, #764ba2)" --max-rows 14 --output theme-macos-catppuccin-latte.png -- snaptty --list-themes
```

![macos window theme with Catppuccin-Latte color theme](https://raw.githubusercontent.com/rburmorrison/snaptty/main/docs/images/theme-macos-catppuccin-latte.png)

### `windows` + Dracula

```bash
snaptty --window-theme windows --theme Dracula --background "linear-gradient(135deg, #667eea, #764ba2)" --max-rows 14 --output theme-windows-dracula.png -- snaptty --list-themes
```

![windows window theme with Dracula color theme](https://raw.githubusercontent.com/rburmorrison/snaptty/main/docs/images/theme-windows-dracula.png)

### `linux` + Gruvbox Dark

```bash
snaptty --window-theme linux --theme "Gruvbox Dark" --background "linear-gradient(135deg, #667eea, #764ba2)" --max-rows 14 --output theme-linux-gruvbox-dark.png -- snaptty --list-themes
```

![linux window theme with Gruvbox Dark color theme](https://raw.githubusercontent.com/rburmorrison/snaptty/main/docs/images/theme-linux-gruvbox-dark.png)

### `teletype` + Solarized Light

```bash
snaptty --window-theme teletype --theme "Solarized Light" --background "linear-gradient(135deg, #667eea, #764ba2)" --max-rows 14 --output theme-teletype-solarized-light.png -- snaptty --list-themes
```

![teletype window theme with Solarized Light color theme](https://raw.githubusercontent.com/rburmorrison/snaptty/main/docs/images/theme-teletype-solarized-light.png)

## License and Acknowledgements

`snaptty` is licensed under the [GNU Affero General Public License v3.0 or later (AGPL-3.0-or-later)](https://github.com/rburmorrison/snaptty/blob/main/LICENSE).

See [THIRD_PARTY_NOTICES.md](https://github.com/rburmorrison/snaptty/blob/main/THIRD_PARTY_NOTICES.md) and [THIRD_PARTY_THEMES.md](https://github.com/rburmorrison/snaptty/blob/main/THIRD_PARTY_THEMES.md) for full third-party attribution and license texts.

`snaptty` builds on and bundles the following major projects:

- **[kitty](https://github.com/kovidgoyal/kitty) & [kitty-themes](https://github.com/kovidgoyal/kitty-themes)**: `snaptty` supports Kitty's `.conf` theme format, derives its `default-dark` palette from kitty's default terminal colors, and bundles a license-verified set of community themes from `kitty-themes`.
- **[JetBrains Mono](https://github.com/JetBrains/JetBrainsMono)**: bundled default monospace typeface (SIL Open Font License 1.1).
- **[Nerd Fonts](https://github.com/ryanoasis/nerd-fonts)** (`Symbols Nerd Font Mono`): bundled symbol font for terminal glyphs and icons (MIT License).
