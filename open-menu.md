# Open terminal menu

**High priority.** Make sources easy to find as the list grows.

## Decisions

- Show one list when all entries fit within half the screen height.
  An exact fit stays in one list.
- When the list needs more space, group entries by source type.
  Open each group as a submenu.

## Open questions and proposed answers

- Which height sets the threshold? Use the available height of the
  ZYTerm window. Measure rows at the current font size and scale.
  Decide whether notices and margins count toward the limit.
- Which groups appear? Use serial ports, consoles, Docker and Podman.
  Show the entry count beside each group. Hide empty groups.
- What if all entries belong to one group? Keep one scrolling list.
  Let long submenus use the current menu limit of 80% of the window.
- How should entries be ordered? Keep the current order in the flat
  list and within each group. Ports and consoles follow last use.
  Containers follow engine and name.
- Where does search look? Search all sources from the root and only
  the current group from a submenu.
- When may the menu switch layouts? Allow a late engine reply to
  change the layout until the first navigation or search action.
  Then keep the layout until the menu closes. Continue to refresh
  entries and counts. Should resizing the window follow the same rule?
- What if the selected entry disappears? Clear the selection so Enter
  cannot open its replacement. Return to the root if the group empties.

## Work

- [ ] Settle the open questions. Check the height calculation against
  the menu widget so the two use the same row measurements.
- [ ] Build both layouts in `src/ui/connect.rs`. Keep existing source
  actions, including the default source choice and the command form.
- [ ] Update the open menu in `src/app.rs` on the existing refresh cycle.
  Preserve the search text, level and selection by source ID where possible.
  Identify each container by engine and ID.
- [ ] Test just below, at and above the threshold. Vary window height,
  font size and scale. Cover empty, single and mixed groups.
- [ ] Drive the window by keyboard and mouse. Check search, Back, Enter
  and Escape. Test a port removal and a late engine reply during navigation.
  Select containers with the same name on different engines.
- [ ] Check both layouts in rendered windows and update the source menu docs.
