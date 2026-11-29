# Third-Party Notices

This document records attribution and license notices for third-party creative assets, color
palettes, and bundled fonts distributed in the `snaptty` repository. Rust crate dependencies are
tracked separately in `Cargo.toml` and `Cargo.lock`.

## Bundled Color Themes

### `default-dark` (`resources/themes/default-dark.conf`)

- **Origin**: Authored from scratch for `snaptty` using the default terminal color palette values
  (foreground, background, cursor, selection, and ANSI `color0`–`color15`) of the
  [kitty](https://sw.kovidgoyal.net/kitty/) terminal emulator by Kovid Goyal.
- **Upstream Project**: <https://github.com/kovidgoyal/kitty> (licensed under GPL-3.0).
- **Notice**: No kitty source code or configuration files are copied in `resources/themes/default-dark.conf`.

### `default-light` (`resources/themes/default-light.conf`)

- **Origin**: Original light palette authored for `snaptty` as a contrast-tuned light counterpart
  to `default-dark`.
- **License**: `AGPL-3.0-or-later` (same license as `snaptty`).

### Bundled Kitty Themes (`resources/themes/kitty-themes.zip`)

- **Upstream Project**: <https://github.com/kovidgoyal/kitty-themes>
- **Filtering & Provenance**: Curated automatically via `cargo run -p xtask -- sync-kitty-themes` to
  include only themes declaring an explicit, unambiguous AGPL-3.0-compatible license and passing
  `snaptty`'s Kitty `.conf` parser.
- **Full Attribution & License Texts**: See [THIRD_PARTY_THEMES.md](THIRD_PARTY_THEMES.md).

## Bundled Fonts

### JetBrains Mono (`resources/fonts/JetBrainsMono-*.ttf`)

- **Version**: `v2.304`
- **Upstream Project**: <https://github.com/JetBrains/JetBrainsMono>
- **Bundled Files**:
  - `resources/fonts/JetBrainsMono-Regular.ttf`
  - `resources/fonts/JetBrainsMono-Bold.ttf`
  - `resources/fonts/JetBrainsMono-Italic.ttf`
  - `resources/fonts/JetBrainsMono-BoldItalic.ttf`
- **Copyright**: Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono)
- **License**: SIL Open Font License, Version 1.1

```text
Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
https://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the fonts or their derivatives.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

### Symbols Nerd Font Mono (`resources/fonts/SymbolsNerdFontMono-Regular.ttf`)

- **Version**: `v3.5.1` (`NerdFontsSymbolsOnly`)
- **Upstream Project**: <https://github.com/ryanoasis/nerd-fonts>
- **Bundled File**: `resources/fonts/SymbolsNerdFontMono-Regular.ttf`
- **Copyright**: Copyright (c) 2014 Ryan L McIntyre
- **License**: The MIT License (MIT)

```text
The MIT License (MIT)

Copyright (c) 2014 Ryan L McIntyre

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE FONT SOFTWARE.
```
