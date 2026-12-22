# Selection drag scrolling

Dragging a selection handle does not scroll the terminal when the handle is
moved beyond the visible screen. Selection made with a mouse drag does scroll
there.

Unify the scrolling and selection boundary update mechanisms so dragging either
handle uses the same edge scrolling as mouse selection.
