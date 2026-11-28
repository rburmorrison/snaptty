# Third-Party Notices

This document records attribution and license notices for third-party creative assets, color
palettes, and bundled fonts distributed in the `snaptty` repository. Rust crate dependencies are
tracked separately in `Cargo.toml` and `Cargo.lock`.

## Bundled Color Themes

### `default-dark` (`src/theme/builtin/default-dark.conf`)

- **Origin**: Authored from scratch for `snaptty` using the default terminal color palette values
  (foreground, background, cursor, selection, and ANSI `color0`–`color15`) of the
  [kitty](https://sw.kovidgoyal.net/kitty/) terminal emulator by Kovid Goyal.
- **Upstream Project**: <https://github.com/kovidgoyal/kitty> (licensed under GPL-3.0).
- **Notice**: No kitty source code or configuration files are copied or redistributed in `snaptty`.

### `default-light` (`src/theme/builtin/default-light.conf`)

- **Origin**: Original light palette authored for `snaptty` as a contrast-tuned light counterpart
  to `default-dark`.
- **License**: Same license as `snaptty`.

## Bundled Fonts

No third-party fonts are currently bundled in this repository.

When bundled fonts (such as JetBrains Mono under the SIL Open Font License 1.1) or additional
curated third-party color themes are added in future milestones, their upstream project URL,
copyright notice, and full required license text must be added to this file before merging.
