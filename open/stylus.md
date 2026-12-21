# Graphics tablet and stylus

**Blocked on winit.** Wait for native pen events on each platform.
Start with Wayland and Windows as each becomes ready. X11 has the lowest
priority. Wait for winit to support it. Do not hold up the other platforms.

## Controls

Put Graphics Tablet under Accessible Controls,
beside On-Screen Controls and [Gamepad](gamepad-access.md).

- Track the pen position while it hovers. Keep pen and finger input separate.
- Treat tip contact as a primary press and lift as release. Drag to select text.
- Track each side button independently of tip contact.
- Hold a side button over the terminal and move the pen in the air to scroll.
  Reuse the right-drag calculation in zyt-term-egui, including partial lines.
- Ignore pressure, tilt and rotation.

## What blocks each platform

Checked on 2026-12-21. ZYTerm uses winit 0.30.13 and egui 0.37.0.
This stack has no distinct pen input path to the widget. On Windows,
winit reports the pen as touch. The [0.31 beta releases](https://github.com/rust-windowing/winit/releases)
add tablet events. These gaps remain in 0.31.0-beta.5.

| Platform | Missing behavior | Upstream |
| --- | --- | --- |
| Wayland | The first side button and the tip both report Contact. Give them distinct button IDs so a side press cannot start a selection. | [Fix #4851](https://github.com/rust-windowing/winit/pull/4851) closed without merging. |
| Windows | Button events follow contact down and up. Hover updates drop the barrel flag. Report side press and release while hovering. Track leaving range separately from lifting the tip. | [Win32 event loop](https://docs.rs/crate/winit-win32/0.31.0-beta.5/source/src/event_loop.rs) |
| X11 | No native tablet tool events for hover, tip and side buttons. | [Implementation #4633](https://github.com/rust-windowing/winit/pull/4633) pending. |

After a winit release, check that [egui-winit and eframe](https://github.com/emilk/egui/pull/7731)
pass the tool type, motion and button changes through to ZYTerm.
A version update alone does not establish support.

## Checks before enabling a platform

- [ ] On a real tablet, press and release each side button without touching
  the surface. Check the events both at rest and in motion.
- [ ] Scroll by hovering with the button held. Check that the gesture does
  not select text, open a menu or send mouse clicks to the terminal program.
- [ ] Stop scrolling on release, loss of proximity or loss of window focus.
  Returning the pen must not resume the old gesture.
- [ ] Check that tip drag selects text and finger input stays independent.
  A pen tap must act once even if the driver also emulates a mouse.
