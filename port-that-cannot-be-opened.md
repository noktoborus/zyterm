# A port that cannot be opened

Put off on 2026-11-13 by the user's word. Seen: a port that cannot be opened
can flood the desktop with notifications and freeze ZYTerm. Check that the
window stays responsive while the port is unavailable. The code reports a
refusal once
(`Supervisor::try_open` says a failure until the next one differs, and
`App::report` drops the text said last), so what floods is not known yet: a
journal of messages (`docs/journal.md`) of such a run says it.

- Decided: after a refusal other than `NotFound` (no permission, busy, a fault
  of the driver) the worker waits longer before the next try, twice as long
  each time, from `scan_interval` up to 10 s, a constant. `NotFound` keeps
  `scan_interval`: it waits for a device to be plugged in.
- Decided: an opening counts as real when the port stays open at least as long
  as the interval waited before it; a shorter one is a failed try, and the
  interval goes on growing.
- Open: a port that lives longer than `scan_interval` and then falls is real by
  that rule each time, so the interval drops back and "the port is back"
  (`lost.back`, said on every `Opened` after a loss, never filtered) is said
  each round. Proposals: (1) after a real opening the interval shrinks by half
  for every interval the port stays open, instead of at once; (2) "the port is
  back" is said only after "the port was lost" was shown for that loss; (3)
  both, the one proposed.
- Open: a window that does not send the same notification again, the last six
  remembered. To decide: errors alone (`report`) or every notification; six
  alone, or six and a time after which the same one may come again (5 min
  proposed); whether opening a source by hand forgets them, as `open_port`
  forgets `last_notice` now.
