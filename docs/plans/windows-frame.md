# Windows frame

Status: active, Windows verified, owner review on macOS pending

The app draws its own window frame on Windows, so the tabs and the main frame
reach the window's top edge as they do on macOS. Owner, 2026-12-25; this
settles decision 3 of the [Windows phase](windows-phase.md). The approved design and
Windows host work are on `gen-391-windows-frame`. Review on the owner's Mac
remains open.

## Design

Target: `app-shell/window-controls` in the fixture gallery, in light and dark:
`conversation`, `sidePanel`, `settings`, `split`, `splitNarrow`, `narrowInactive` and `buttons`.
Do not change it to match the app. Bring a conflict back with pictures.

- `WindowControls` draws Minimize, Maximize or Restore, and Close, 44 px wide and
  as tall as the top row. It has no behavior of its own.
- The root draws it once, above dialogs, so the window can always be closed.
- `WindowControlsArea covered` tells the shell that the buttons are there. The one
  top row that reaches the right corner then makes room: the main frame, the side
  panel, the Settings tab, the top right pane of a split, or the Dashboard.
- When the top right pane of a split has less than 448 px, its minimum and the
  buttons, both panes start one row lower. Narrow panes scroll sideways, and their
  Close would otherwise lie under the window's buttons.
- macOS passes nothing and stays as it is.

## Host work

1. **Frame.** Turn the system decorations off on Windows only. The `windows`
   array in `tauri.windows.conf.json` replaces the shared one, so repeat its
   size, minimum size, label and `transparent`; without the last, no
   Transparency level shows anything (0.3.2-beta.2). Keep the window's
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

Tested 2026-12-25 on Windows 11 Pro build 26300, WebView2, with the built
Tauri acceptance app and a scripted Codex peer. Display 1 was 1920 × 1080 at
96 DPI and display 2 was 1440 × 1080 at 144 DPI. The results combine the
frame and Snap builds. After the final focus fix, rechecked minimize, restore,
dialog controls, Snap hover and close at both scales and captured the five
states in both themes. The initial frame checks cover `c6ef4744`. The narrow
tab retest below covers `5a06edc4`.

| Check | Expected | 100% | 150% |
| --- | --- | --- | --- |
| Drag an empty part of each top row | The window moves; dragging down from maximized restores it | Moved on all tested rows. Dragging down restored. | Moved on all tested rows. Dragging down restored. |
| Double-click an empty part | Maximizes and restores; the glyph follows | Pass, Maximize → Restore → Maximize. | Pass, glyph followed both transitions. |
| Resize from all edges and corners | Works, including the top edge above the tabs | Pass, four edges and four corners, including above tabs and Maximize. | Pass, all eight grips including the top strip. |
| Maximize | Nothing is cut off at the screen's edges; an auto-hidden taskbar still opens | Pass, 1920 × 1032 fixed and 1920 × 1079 auto-hidden. Bottom edge revealed the bar. | Pass, 1440 × 1008 fixed and 1440 × 1079 auto-hidden. Bottom edge revealed the bar. |
| Win+arrows; pointer over Maximize | The window snaps; the Snap menu opens | Win+Left snapped. Hover opened Snap layouts. | Win+Left snapped. Hover opened Snap layouts. |
| Alt+Space, Alt+F4, Win+Down | As in any Windows app | System menu opened, close requested, Down restored then minimized. | System menu opened, close requested, Down restored then minimized. |
| Close with work running | The same confirmation on every path | Button, Alt+F4 and WM_CLOSE showed the same prompt. Cancel kept work running. Quit exited. | Same three paths and outcomes. Escape also kept work running. |
| Dialog open; first run; Settings; side panel; split; Dashboard | All three buttons are visible, uncovered and work | Pass in all six states. Caption actions kept the dialog open. | All three worked in all six states. |
| Narrow split and side panel with running work | Scroll tabs without covering them or moving the window | Pass at 893 × 614 and 833 × 614. Drag, Shift+wheel and Tab worked in both. | Pass at 1340 × 920 and 1250 × 920. Drag, Shift+wheel and Tab worked in both. |
| Move between displays with different scales | Buttons and hit targets stay aligned | Returned from 150%. Maximize hit width 44 physical px, hover and click aligned. | Dragged from 100%. Maximize hit width 66 physical px, hover and click aligned. |
| High contrast and keyboard | Buttons are visible and named, with a visible focus | Pass, named glyphs, visible focus ring, Tab, Enter and Space. | Pass, named glyphs, visible focus ring, Tab, Enter and Space. |

- Dragged empty space in the sidebar, tab row, first run, Settings, Dashboard,
  side panel and both split panes. The restored window kept its rounded corners
  and shadow. Releasing a press outside Maximize canceled it.
- Tab reached the caption from the confirmation. Pressing Close again left it
  open. At 100% canceling a confirmation over an expanded native page preview
  returned to the preview. Closing an idle window exited without a prompt.
- Compared `conversation`, `sidePanel`, `settings`, `split` and `narrowInactive`
  in light and dark against `07fdec69` at 1280 × 800 and 800 × 800 (inactive).
  The buttons occupy the same 44 × 36 CSS px each. The fixture includes a
  simulated 1 px border. The built app reaches the client edge. Session content
  differs. The fixtures, shared layout and base and macOS window configs are
  unchanged.
- Reproduced two-axis scrollbar overlap on `c8a42e1c` at both scales. At
  150% the same views on `07fdec69` had no tab scrollbars. Retested the
  Windows app at `5a06edc4` with the same client sizes and scripted session.
  A 4 CSS px horizontal thumb fits below the tabs and appears on hover or
  focus. Neither strip overflowed vertically. Dragging the thumb scrolled
  the tabs. Dragging empty space in the split still moved the window.
  Maximize, restore, minimize and close confirmation worked at both scales.
- At `5a06edc4` a narrow split left 25 CSS px for the right tab, and the window's
  buttons covered the right pane's Close: at 800 px a click there closed the
  window. The panes now start below the buttons. Checked in the fixtures on macOS
  at 800, 893, 1100, 1170, 1180 and 1280 px, also scrolled to the end.
- The existing quit message mentions Keep sessions running, unavailable on
  Windows.
- Restored both displays to 100%, fixed taskbars and high contrast off.

### Narrow split retest on Windows

Built `fc9bc24c` with `pnpm native:build` on 2026-12-25. Tested the native
WebView2 app with the sidebar open, two equal panes, a running scripted session
and different unsent drafts in the two panes. Widths are measured with
`innerWidth`. At 150% the 1100 px and resize runs extended onto the first
display. WebView2 reported 1.5 and the window stayed at 144 DPI.

| Width (CSS px) | Scale | Close pane | Window buttons and Snap | Empty row drag and double-click |
| --- | --- | --- | --- | --- |
| 800 | 100% | Pass, left at start and right after scrolling 120 px | Pass | Pass |
| 800 | 150% | Pass, left at start and right after scrolling 120 px | Pass | Pass |
| 893 | 100% | Pass, left at start and right after scrolling 27 px | Pass | Pass |
| 893 | 150% | Pass, left at start and right after scrolling 26.67 px | Pass | Pass |
| 1100 | 100% | Pass, both visible without scrolling | Pass | Pass |
| 1100 | 150% | Pass, both visible without scrolling | Pass | Pass |

- The 800 px app matched the `splitNarrow` row positions at both scales
  after accounting for the fixture's 1 physical px border. Both panes began
  36 CSS px below the caption at all three widths. At 800 and 893 px the
  right Close pane button needed horizontal scrolling to be fully visible.
  At the right end it closed only that pane. Closing either pane left the
  window open and preserved the opposite draft.
- At every size, dragging the blank row moved the window and double-clicking
  maximized it. Minimize, Maximize and Restore worked. Hover opened the Windows
  Snap menu. Close window prompted for running work and Escape kept both
  panes. Confirming Quit exited the app at each scale.
- Dragged the window edge from 1130 to 1222 CSS px and back. Both panes moved
  together once per crossing, from y=36 at 1175 to y=0 at 1176 and above.
  No flicker or missing draft appeared in the WebView2 animation frame samples
  (424 at 100%, 421 at 150%). This sampled layout and draft values, without
  recording the desktop compositor. Restored display 2 to 100%.

### Checks

Passed `pnpm check --quick` after its dry run, `pnpm check:ui`,
`pnpm check:platform-seams`, `pnpm native:build` and focused
`pnpm test:native --built --codex --case` runs for `C7-window-layout`,
`C7-window-close-confirm` and `C7-minimize`. Minimize initially left WebView2
visible because the client size stayed nonzero. The case passed after following
the native minimized state. The final build also restored the active glyph
color after WebView2 regained focus.

**Not run**

- macOS build and app, full native suite and full `pnpm check`
- Screen reader, selecting a Snap flyout tile and the extra nested native
  preview check at 150%

If the frame breaks moving, resizing or closing the window and cannot be fixed, turn the
decorations back on and leave `WindowControlsArea` out: the shell needs no other change.

## Implementation review

- **State:** no blocking findings
- **Last review:** Independent Codex reviewer `frame_qa`, 2026-12-25, reviewed
  the Windows tab changes at `5a06edc4`. Retaining a draggable thumb resolved
  the pointer access finding. No remaining findings.
- **Frame review:** Independent Codex reviewer `frame_qa`, 2026-12-25, through
  `c6ef4744`. Reviewed frame control, close, minimize, dialog and Snap paths,
  including the final focus and permission changes. The native dialog finding
  was fixed and rechecked.
- **Open findings:** none in the host work. Windows acceptance for `fc9bc24c` is recorded above.

## Review

Return the commits, the table above with a result for each row, the captures and
any check that was not run. The review covers the diff, the macOS app
and the pictures against the fixtures.
