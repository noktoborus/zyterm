# glyphs

Every glyph the fonts of egui carry, as a list.

## Scope

- Runs without a window: `egui::Context` is run for one frame with nothing in
  it, which is all the toolkit needs to build its fonts, so it works in a
  container or over ssh.
- It prints first which fonts the toolkit holds and which family each answers
  (`# loaded: 4`, a line per font), because a glyph belongs to a face and a face
  is reached through a family. A font no family asks for says so.
- Without an argument it lists the interface icons. A path selects another font.
- The list goes to standard output and to a file (`glyphs.txt`, or `--out`).
  The file is written before the glyphs are printed, so a reader that stops
  early still leaves it behind.
- A line is three columns, tab separated: `U+2699\t⚙\ticons.ttf`.
- It asks the charmaps, not `Fonts::has_glyph`, which is the reason to have it:
  that one answers no for every code point whose first face in the chain is also
  the face the replacement glyph comes from, and it called the magnifier
  `U+1F50D` and the check mark `U+2714` missing while both are carried.

A line of the list:

| column | |
| --- | --- |
| the code point | `U+2699` |
| the glyph | empty for a control character |
| the faces | the ones that carry it |

`src/ui/icons.rs` picks icons from this list rather than guessing —
`AGENTS.md`, `RULE icon.search`.

## Usage

```sh
cargo run -p glyphs                        # the interface icons
cargo run -p glyphs -- --out icons.txt     # the same, written elsewhere
cargo run -p glyphs -- /path/to/font.ttf   # one font file
```

## Boundaries

The tool embeds the icon font. No other crate depends on it.
It installs nothing and asks the font service of the platform for nothing.

## Errors

`Result<T, GlyphsError>`: `Font`, `Write`, `NoGlyphs`. Each names the path it
was about; the tool prints it with its source and exits failing.
