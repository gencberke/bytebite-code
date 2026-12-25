# Windows frame

Status: active, design drawn, host work open

The app draws its own window frame on Windows, so the tabs and the main frame
reach the window's top edge as they do on macOS. Owner, 2026-12-25; this
settles decision 3 of the [Windows phase](windows-phase.md). The design is
drawn. The host work below is open and needs a Windows machine. It ends with a
review on the owner's Mac.

## Design

Target: `app-shell/window-controls` in the fixture gallery, in light and dark:
`conversation`, `sidePanel`, `settings`, `split`, `narrowInactive` and `buttons`.
Do not change it to match the app. Bring a conflict back with pictures.

- `WindowControls` draws Minimize, Maximize or Restore, and Close, 44 px wide and
  as tall as the top row. It has no behavior of its own.
- The root draws it once, above dialogs, so the window can always be closed.
- `WindowControlsArea covered` tells the shell that the buttons are there. The one
  top row that reaches the right corner then makes room: the main frame, the side
  panel, the Settings tab, the top right pane of a split, or the Dashboard.
- macOS passes nothing and stays as it is.

## Host work

1. **Frame.** Turn the system decorations off on Windows only. Check how
   `tauri.windows.conf.json` merges: a `windows` array there may replace the
   shared one, so keep the size, minimum size and label. Keep the window's
   shadow and rounded corners.
2. **Source.** Add a platform source beside `real-source/window-close-source.ts`
   that reads and follows maximized and focus state and sends minimize, toggle
   maximize and close. Grant only the window permissions it calls in
   `src-tauri/capabilities/main.json`.
3. **Root.** In `app/main.tsx`, on Windows, wrap the app in
   `<WindowControlsArea covered>` and draw `<WindowControls>` beside it, outside
   `FirstRunGate`, so the first run and a loading or failed screen have it too.
4. **Close.** Close takes the same path as the system's button and Alt+F4,
   including the [confirmation](../specs/window-close-and-quit.md). Never
   destroy the window directly.
5. **Dialogs.** An open dialog disables pointer events and hides the rest of the page
   from assistive technology. The buttons must still work and stay
   reachable, and pressing one must not dismiss the dialog.
6. **Snap layouts.** Windows shows them only when Maximize answers the
   `WM_NCHITTEST` message with `HTMAXBUTTON`. The page then gets no pointer events
   there: pass hover and press back through `maximizeState` and handle
   the click in the host. Place the hit target from the measured
   `[data-window-maximize]` button and the display scale. Land this as its own commit,
   after the rest works.

## Acceptance

In the built app on Windows 11, at 100% and 150% scale:

| Check | Expected |
| --- | --- |
| Drag an empty part of each top row | The window moves; dragging down from maximized restores it |
| Double-click an empty part | Maximizes and restores; the glyph follows |
| Resize from all edges and corners | Works, including the top edge above the tabs |
| Maximize | Nothing is cut off at the screen's edges; an auto-hidden taskbar still opens |
| Win+arrows; pointer over Maximize | The window snaps; the Snap menu opens |
| Alt+Space, Alt+F4, Win+Down | As in any Windows app |
| Close with work running | The same confirmation on every path |
| Dialog open; first run; Settings; side panel; split; Dashboard | All three buttons are visible, uncovered and work |
| Move between displays with different scales | Buttons and hit targets stay aligned |
| High contrast and keyboard | Buttons are visible and named, with a visible focus |

Capture the five window fixtures' states from the app in light and dark for the
comparison. Run the [checks for the changed files](../testing.md) and confirm that
the macOS configuration did not change.

If the frame breaks moving, resizing or closing the window and cannot be fixed, turn the
decorations back on and leave `WindowControlsArea` out: the shell needs no other change.

## Review

Return the commits, the table above with a result for each row, the captures and
any check that was not run. The review covers the diff, the macOS app
and the pictures against the fixtures.
