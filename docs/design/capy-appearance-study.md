# Capy appearance study

The owner examined the installed Capy Mac app as a second visual reference and,
on 2026-11-20, chose its frame and distribution for ByteBite Code. The first candidate
only recolored the existing shell; the connected revision below changes the
shared composites, so the fixtures and the real app move together. The owner
approved the resulting fixtures in the design walk-through
([GEN-30](https://linear.app/gencberke/issue/GEN-30),
[D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)).
Comparing the real app with them, and pinning the baseline, is
[GEN-130](https://linear.app/gencberke/issue/GEN-130). How the system is built is
in the [style guide](STYLEGUIDE.md); the choices per surface are in
[surfaces](surfaces.md).

## What Capy showed

The reference is the installed Capy 0.9.2 Mac app, observed on 2026-11-20. The
selected theme was Capy, with System resolving to dark and Dither selected as
the background effect. The dark chrome, inset conversation, raised composer
and stronger floating surfaces make the hierarchy clear. The texture is visible
at launch and recedes once there is a conversation. Appearance previews themes
as miniature windows, with separate light and dark palettes.

Capy's outer strip opens threads and app pages. The inner strip opens the active
thread's tools, including Diffs, Files, Setup, Browser and terminal. The model
menu presents a provider-grouped list beside reasoning and usage details.
Search, project setup, Settings, Threads, Issues, Pull Requests, Automations,
Explore and Drive provided additional examples of how the same visual roles
hold across dense and empty surfaces. [Capy desktop](https://docs.capy.ai/desktop)

The installed bundle identifies Electron and React. The compiled stylesheet
identifies Tailwind CSS 4.3.3, its text stack points to Inter Variable, and the
renderer includes Base UI's portal and focus-guard markers. Those are traces of
the underlying runtime and primitives. The palette, dither and shell layout
are application-level design choices. ByteBite Code can try them with its existing
Radix, shadcn and Tailwind setup. [Base UI](https://base-ui.com/react/overview)

Projectless Capy chats ran Claude Haiku 5.5 and GPT-6 Luna at Medium effort.
Haiku's expanded tool record showed the command and actual `printf` output.
Stopping a Luna turn returned the composer to its ready state. Haiku's first
turn showed 14 seconds live and 5 seconds after reopening. Treat the labels as
observations of the UI for those turns.

## Owner choices

- **Taken:** Capy's frame and distribution: a darker chrome under the sidebar and
  window bar, one inset panel with rounded corners for the work, sentence-case
  section headings with their action, a soft current row, the status bar as the
  sidebar's foot (a row of icons), a borderless user
  bubble, the centered Turn bar (since D-62 a left-aligned Turn line), a rounded-square send button and a mark on the
  empty New session canvas.
- **Color:** ByteBite Code stays monochrome. Capy's orange accent is not taken; the
  mark is ink of the text color.
- **Tabs:** one Session tab strip, after Capy's window tabs. Capy's second, inner
  strip of thread tools is not taken: Changes stays the right side of the panel.
- **Kept from ByteBite Code:** the model picker with its effort and options panel, the
  launch pickers, the Turn receipt and every conversation composite.
- **Second look, same day:** search and New session went back into the sidebar
  as wide rows (Capy's sidebar icons on the window bar were dropped). The status
  bar became icons only: Settings, then Usage, Resources and Keep computer awake;
  the working count was removed. The composer floats over the transcript, and
  its liquid glass is a Transparency setting, off by default. Tabs show the provider's mark instead of state. The side panel
  lists its tools and each Session remembers its own, as T3 Code's right panel
  does.
- **Third round, same day:** Capy's cohesion carried into the system. Surfaces
  separate by a step of tone instead of a box; four type sizes and two weights;
  radii of 8, 12 and 16 px and spacing on 4 px steps. A Session row lost its
  branch line. The dither texture on New session gave way to ByteBite Code's own mark,
  the still ASCII hammerhead from its first app, which is also the app icon.
- **Approved:** after an independent design review and its fixes, the owner
  approved the fixtures. An open Session's branch is not shown for now, and
  Pinned rows omit their Project.

## The connected revision

| Area | What changed |
| --- | --- |
| Shell | `AppShell` paints the chrome (`sidebar` tokens) and puts the conversation and the side panel into one edgeless `surface-panel`. The window bar carries the traffic lights, the sidebar toggle, the tabs (`SessionTabStrip`) and the Session's actions. The status bar is the sidebar's foot. |
| Sidebar | The original `SidebarContent` opened with a search pill and the New session row. The [current sidebar](surfaces.md#shell-and-sidebar) uses a search icon beside the app name. `SessionSection` headings are sentence case (`text-label`) with an optional action; the real Projects heading adds a project. The current row is a soft fill. |
| Status bar | Icons only (`StatusBarIcon`): Settings; Usage (`ProviderUsageIndicator`, pending design), Resources and Keep computer awake, each with its state in the tooltip. |
| Tabs | `components/session-tabs/`: provider mark and title; the strip follows the app's selection ([Projects and Sessions](../specs/projects-and-sessions.md#ui)). |
| Side panel | `components/side-panel/`: the tool list (`PanelTools`), Changes' back button and each Session's own panel (`useSidePanel`). |
| Conversation | Borderless user bubble, a quiet left-aligned Turn line (D-62; first a bar centered between hairlines), rounded-square send button and a filled Stop. The composer and the task tray on it are `surface-glass`, glass under the Glass composer setting; the transcript runs on beneath them and fades out along the panel's foot. |
| New Session | No visible title; the app's hammerhead (`HammerheadArt`, `hero`) rises faint above the launch controls. |
| Rhythm | After Capy's cohesion: surfaces separate by a step of tone instead of a box (chrome, panel, raised, inset); four type sizes and two weights; radii 8, 12 and 16 px; spacing on 4 px steps. `pnpm check:ui` enforces the mechanical part (STYLEGUIDE). |
| Settings | `SettingsPage` uses the same frame: the page list on the chrome, the page in the panel, the breadcrumb on the window bar. |
| Tokens | Dark chrome `#0f0f0f`, panel about `#1b1b1b`, cards and menus a step above it; the light chrome is `#f3f3f3` under a white panel. Warm and Cool keep the same steps. |

## What Captain suggests for Bots

The test promoted a projectless Luna chat to a private Captain. It kept the
chat history and opened an Overview beside it. A synthetic `DIGEST.md` eventually
appeared in the Captain's Drive and could be read there. Capy showed a failed
step and a delay before the file surfaced. The crew was empty. Automation
exploration reached the unsaved editor. [Capy Captains](https://docs.capy.ai/captains)

For ByteBite Code's proposed Bot, the useful pattern is a durable identity and chat
alongside a short work summary, a visible Needs you signal and links to child
Sessions. A child Session can open in the same Session strip. Present the
summary as current after its storage receipt and show pending requests from
their actual state. Bot lifecycle, access and scheduling belong to the future
Bot design. [Bot glossary entry](../glossary.md#agents)

## Compare the fixtures

Run `pnpm --dir apps/desktop fixtures`. The shell states are in
`components/app-shell/app-shell` (settled, working with an approval, collapsed,
New session, Changes open, the side panel's tools, the glass composer
and the translucent states) and the strip
alone in `components/session-tabs/session-tab-strip`. The first, recolor-only
candidate fixture was removed once the direction was chosen; its commit is
`b7c1121`. Compare in light and dark with Neutral, Warm and Cool, and follow the
[parity workflow](../workflows/ui-parity.md) for the assembled app.
