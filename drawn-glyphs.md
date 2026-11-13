# Glyphs drawn by zyterm, not by a font

Some characters are parts of a picture, not letters. A program puts them side
by side, and expects every one of them to fill its cell exactly. zyterm takes
them from the fonts. A font that has them leaves gaps between the cells; a
font that does not have them hands them to a fallback of another width and
baseline, or to nothing. kitty, foot, wezterm and ghostty draw them on their
own, from the geometry of the cell.

## What draws them

term.everything (in /opt, `RULE packages.install`) shows the windows of
Wayland in a terminal. In zyterm it draws them with symbols of chafa, since
chafa does not know zyterm (`TERM=xterm-256color`). About 15 seconds of its
output held:

| range | what | count |
| --- | --- | --- |
| U+1FB00–1FB3B | sextants | 8430, with the next row |
| U+1FB3C–1FB8B | wedges, eighths, mosaics | |
| U+2580–259F | block elements | 5703 |
| U+1CD00–1CDE5 | octants (Unicode 16) | 1079 |
| U+2500–257F | box drawing | 726 |
| U+2800–28FF | braille | 300 |

Graphs of btop, of htop and other TUI use the same ranges.

## What to build

- These ranges are drawn by `zyt-term-egui` as shapes in the cell: rectangles,
  triangles, lines, dots. The font is not asked for them.
- The edges stand on whole pixels of the cell. Cells side by side meet with no
  gap and no seam of antialiasing.
- The colours of the cell are used as for a letter: the foreground, the
  background, bold, dim, inverse.
- A shape is cached for a size of the cell, as a glyph is.
- A switch in the settings turns it off, for a font that is wanted.

## Open questions

- Box drawing: lines of the width of the font, or of a width of zyterm. The
  rounded corners (U+256D–2570) and the diagonals (U+2571–2573).
- Shades (U+2591–2593): a pattern of dots, or a colour mixed.
- Braille: round dots, or square ones.
- How a picture of a test is made: one row of each range, against the font.
