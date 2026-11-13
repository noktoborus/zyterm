# Size

The goal: a smaller code base with the same features (`AGENTS.md`, *Size*;
`docs/tools.md`). Put off on 2026-10-23 until the telnet server was done.

- The tools first. `rustloc` is missing from `/opt/packages.sh`, so `size`
  and `files` do not run. `clones` printed "0 clones" with no Java, and the
  lexer of PMD skips 15 files on a string that ends in `\\` before another
  string on the line: give PMD a copy where `\\` is two other characters.
  `cover` mangles names and counts a closure as a function.
- Reports to add: `refs` from `rust-analyzer lsif` (items nobody uses,
  functions of one caller, items only tests use) and `lints` (warnings of
  clippy by lint).
- Then, one commit each: items nobody uses; functions that only pass a call
  on; fixes of clippy; the clones, the largest first (the setup of the
  tests); the largest files (`src/app.rs`, `view.rs` of `zyt-term-egui`,
  `src/ui/settings.rs`, `emulator.rs` of `zyt-term`).
- Open: whether `experiments/*` is in scope; `luacheck` for Lua or CPD alone;
  the branch.
