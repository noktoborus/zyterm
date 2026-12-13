# Open terminal menu

**High priority.** Make sources easy to find as the list grows.

## Open questions and proposed answers

- Where does search look? Search all sources from the root and only
  the current group from a submenu.
- When may the menu switch layouts? Allow a late engine reply to
  change the layout until the first navigation or search action.
  Then keep the layout until the menu closes. Continue to refresh
  entries and counts. Should resizing the window follow the same rule?

## Work

- [ ] Pin the revision with `auto_group` and `MenuItem::group` after publication.
- [ ] Vary font size and scale. Check the empty list.
- [ ] Check mouse navigation, search and Back. Test a port removal
  and a late engine reply during navigation. Select containers with
  the same name on different engines in grouped mode.
