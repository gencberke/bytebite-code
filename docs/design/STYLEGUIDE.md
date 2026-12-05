# Sphyrna UI Style Guide

Rules for every UI change. Token values live in `apps/desktop/src/styles/main.css` (canonical); this file documents roles and rules, not values.

Three references, each for one thing. T3 Code decides behavior ([D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior)). Orca gives the primitives, the density and the UX rules (`orca-reference/` holds its upstream documents), but not its screen structure: Orca is organized around worktrees and terminals, Sphyrna around projects, sessions and turns. The Capy desktop app gives the window's frame and its layering by tone ([Capy appearance study](capy-appearance-study.md), [D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)): a darker chrome holds the sidebar and the window bar, and one inset panel with rounded corners holds the work. Monochrome and the hammerhead are Sphyrna's own. Where a surface is decided, [surfaces](surfaces.md) records the owner's choice; this guide says how every surface is built.

## Principles

The system exists so that the next screen already looks like the rest without anyone choosing a value. Every rule below follows from one of these; when a rule seems not to fit, go back to them.

1. **The work is the content; the app recedes.** Sphyrna frames a conversation and what an agent does. The chrome is darker and quieter than the panel that holds the work, and color only marks state.
2. **Tone before line.** Layers separate by a step of tone (chrome, panel, raised, inset), so the eye reads depth without counting boxes. A line appears only where tone cannot do the job ([Surfaces](#surfaces)).
3. **Few values, used everywhere.** Four type sizes and two weights; three radii (plus `full` for pills and `xs` for small marks); spacing on the 4px grid; five control heights, with the palette's search field the one exception. Hierarchy comes from the text color steps and position, not from new sizes. A value the system lacks becomes a token, never a one-off.
4. **The role decides the value.** A control's height, a surface's radius and a row's padding follow from what it is (a toolbar control, a surface, a list row), so neighbours line up on their own.
5. **Truthful and calm.** Feedback matches real state and real duration; motion is short, has a purpose and honors reduced motion; nothing moves for decoration except the ocean scene (D-68).
6. **Checked, not remembered.** `pnpm check:ui` enforces the mechanical part, a fixture shows each state in light and dark, and the [parity workflow](../workflows/ui-parity.md) compares the real app with it.

## Identity

Monochrome and quiet. Neutral grays carry the chrome; color is reserved for state (focus ring, destructive, agent status, diff) and for the syntax of code in the file viewer. The app frames a conversation and the work an agent does, so its own chrome should recede. When in doubt:

- Reach for a step of tone before a line, and `muted` / `accent` before color.
- Reach for a CSS variable before a hex value.
- Reach for a `components/ui/` primitive before custom CSS.

One identity exception to "color is for state":

- Use the model maker's original mark (such as OpenAI or Claude), monochrome in the surrounding text color. Treat providers equally.
- The ocean scene's water light, `--ocean-water`, used by the scene alone: the text color in the neutral themes, blue in Cool and Midnight, green in Forest ([D-68](../decisions.md#d-68-the-ocean-scene-replaces-the-turn-sketch-behind-new-session)).

The hammerhead has two monochrome forms. Both come from the silhouette in
`scripts/hammerhead-sketches.mjs`, as selected in [D-57](../decisions.md#d-57-adopt-the-pill-composer-new-session-canvas-and-solid-app-icon).

- New session shows the ocean scene (D-68): the water's light and the swimmers in characters on one canvas, quiet around the greeting and composer, moving at 8 frames a second under the Motion setting and resting while a dialog covers the draft. Where WebGL 2 is missing, the text-colored glow and dot grid stand in. The Turn sketch stays the mark for First run.
- The app icon uses the bolder Solid silhouette entering from the right. The eyes are cutouts in the foreground layer above a dark tile. On macOS, `node scripts/build-app-icon.mjs` uses Xcode to regenerate the tracked asset catalog, ICNS and PNG from the approved SVG layers. The bundle names the layered AppIcon catalog and the development host uses the static fallback.
- A Project is marked by a monochrome folder in a secondary text step, open while its group shows its Sessions (after Codex, owner 2026-11-23); Projects carry no color or initials.

## Layers

| Layer      | Lives in                                 | Rule                                                                                                                                          |
| ---------- | ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| Tokens     | `apps/desktop/src/styles/main.css`       | The only place a raw color, font size, radius or shadow is defined                                                                            |
| Primitives | `apps/desktop/src/components/ui/`        | shadcn (`new-york-v4`, neutral, CSS variables) and the app's own (`IconButton`, `RowButton`, `Field`, `Kbd`, `Spinner`); no product knowledge |
| Composites | `apps/desktop/src/components/<feature>/` | Product pieces: session list row, message, tool-call card, composer                                                                           |
| Screens    | `apps/desktop/src/screens/`              | Layout and data wiring only; no new visual decisions                                                                                          |

A lower layer never imports a higher one; `pnpm lint` (`eslint.config.mjs`) enforces that and keeps copy, state and effects out of screens. A visual decision that a composite needs and no token covers becomes a token first.

## Tokens

- Never hardcode a hex value in component code. A new token goes in `main.css` in both `:root` and `.dark`, is exposed in `@theme inline`, then used.
- Need a tint? `color-mix(in srgb, var(--token) N%, var(--background))` against an existing token, so light and dark stay in step.
- Every change must hold in light and dark, and in each color theme ([Appearance options](#appearance-options)).
- Shapes and states that several components share are recipes: `@utility` classes at the end of `main.css`, listed under [Controls](#controls), [States](#states), [Motion](#motion) and [Surfaces](#surfaces). Use the recipe; do not assemble its classes again.
- `pnpm check:ui` enforces the mechanical part of this guide ([Verifying UI work](#verifying-ui-work)).

## Color roles

Tokens pair a surface with a foreground that meets contrast on it; use them together.

| Token                              | Use for                                                                                                  | Not for                                |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| `background`                       | App canvas                                                                                               |                                        |
| `card`                             | A card raised a step off the panel: a pending request, a setup prompt (`surface-card`)                   |                                        |
| `inset`                            | A well a step below its surface: code, output, a settings group, a box inside a dialog (`surface-inset`) | A control's fill                       |
| `popover`                          | Floating menus                                                                                           |                                        |
| `input`                            | Form field background                                                                                    | Any other surface                      |
| `primary`                          | The single affirmative action in a flow                                                                  | Decoration, hover, secondary actions   |
| `secondary`                        | Lower-emphasis sibling of the primary action                                                             |                                        |
| `muted`                            | De-emphasized text, captions, placeholders, disabled chrome                                              | Body copy                              |
| `accent`, `accent-pressed`         | The hover/current wash of ghost buttons and rows, and its pressed step                                   | Solid filled buttons (use `secondary`) |
| `destructive`                      | Delete, discard, irreversible actions, error states                                                      | Cancel                                 |
| `border`                           | Hairlines: floating surfaces, control edges, and a one-sided rule where two areas of the same tone meet  | Boxing a surface (use a tone step)     |
| `ring`                             | Focus-visible outlines and selection halos                                                               | Persistent decoration                  |
| `sidebar*`                         | The window chrome: the sidebar, the window bar and its tabs, the status bar, the margin around the panel | Any surface inside the panel           |
| `panel`                            | The inset panel: the conversation, the changes panel, the settings pages                                 | The chrome                             |
| `editor-surface`                   | Diff and code viewer panes                                                                               | App chrome                             |
| `agent-working`, `agent-question`  | Agent run state: working, waiting on the user                                                            | Generic warning or emphasis            |
| `status-success`, `status-warning` | Result and needs-attention states                                                                        | Decoration                             |
| `git-decoration-*`, `diff-*`       | Git status and diff lines                                                                                | Any other state                        |
| `syntax-*`                         | Keywords, types, functions, strings, numbers and constants in the file viewer (`FileCodeView`); each keeps 4.5:1 on the editor surface and a highlighted line | Chrome, state, the transcript's tool icons |
| `chart-1` … `chart-4`              | Chart series and legends (the Usage page): steps of the text color, strongest first                      | State, surfaces, text                  |

List rows: idle transparent, hover `bg-accent`, the persistent current row is `bg-accent` plus `data-current="true"`. Never invent a "selected" color. `RowButton` carries these states ([Controls](#controls)).

The chrome is the exception. The sidebar sits on it (`bg-sidebar`), a step darker than the panel in light and dark, and its rows use the `sidebar-row-*` tokens:

- Hover: `bg-sidebar-row-hover`.
- Current row (`data-current="true"`): a soft fill, `bg-sidebar-row-current`, with no border or shadow. A Session tab on the window bar takes the same two steps.

The shared shape lives in `components/session-list/session-surface.tsx`.

Sidebar structure is drawn by two composites in `components/session-list/session-list-groups.tsx`: `SessionSection` (a sentence-case heading, an optional action such as Add project at its end, and space above; no rule between sections) and `ProjectGroup` (project header; its rows take `underProject` so titles start where the project name starts). Build sidebar lists from them rather than spacing headers by hand.

Sidebar text has three steps:

| Step      | Token                               | Use for                                                                                                       |
| --------- | ----------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Primary   | `text-sidebar-foreground`           | Session titles and project names, at one size and weight. Unread titles are `font-medium`, not brighter.      |
| Secondary | `text-sidebar-secondary-foreground` | Section labels (as category labels), counts, the harness mark, the project on an Activity card. |
| Faint     | `text-muted-foreground`             | The latest-turn preview only.                                                                                 |

## Chat surface

The session view is the product's main surface and has its own token family (`chat-*`), derived from `background` and `foreground` by mix ratios.

- Primary text on the chat canvas: `text-chat-foreground`; titles and emphasis: `text-chat-foreground-strong`; secondary rows and labels: `text-chat-foreground-faint`. Do not soften `text-foreground` by hand (`text-foreground/85`).
- `text-foreground` and `text-muted-foreground` are for text on a lifted surface inside the chat (cards, menus, composer docks).
- Surfaces: `chat-user-surface` for user messages, `chat-code-surface` for code blocks, `chat-inline-code-surface` for inline code, `chat-composer-surface` for the composer.
- State on the canvas: `text-chat-warning`, `text-chat-diff-added`, `text-chat-diff-removed`, `text-chat-unread`. Never raw palette colors (`text-yellow-500`).
- A line of the transcript (a disclosure row, the Turn line) answers the pointer with its text and chevron only, so the conversation stays calm (`RowButton variant="quiet"`). Controls, and rows inside a card or panel, wash with `hover:bg-accent`.
- Prose column is capped at `--chat-content-max-width`.
- A notice the user must read or act on is a `TonedNotice`: a warning in a `surface-inset` well, an error with an attention edge; a title, its body in the faint step, then `sm` actions (outline, with a ghost Dismiss), and raw provider output behind Details. The provider version, provider status, storage and interrupted-Turn notices all use it; the provider status notice takes the version notice's place above the composer. A passing note between Items, such as a model switch, is a one-line faint `PlainNotice`.
- The queue tray (`QueuedMessages`): a header row with the count and a fold control, then one `surface-inset` well per message: its text at `text-sm` clamped to two lines, images as `size-8` thumbnails, and the captured settings and any reason on one `text-chat-foreground-faint` line. The list is bounded (`max-h-72`) and scrolls.
- A Turn is headed by one quiet line at the reply's left edge, "Worked for 22s · GPT-6.2 · 18k tokens" with its disclosure chevron, in `text-chat-foreground-faint` (failed: `text-destructive`); no rules frame it (`TurnLine`, D-62). Model and tokens join once the Turn settles.
- A Markdown table in a reply sits on the canvas, not in a well: a rule under the header and one between rows, the first column on the reply's edge, values that never break inside a cell. A table wider than the column scrolls sideways; its scroll area then takes keyboard focus as a named region and fades the edge that hides columns (`CanvasTable`).
- A folded run of tools says what it did in one sentence joined by commas, with no closing "and": "Read 4 files, ran 2 commands".
- A run's header hugs its sentence with the chevron beside it, like the Turn line. Its glyph names the most telling work: one kind keeps its own; an edit or create makes it a pencil; reading, searching or listing a search; commands alone a terminal; anything else a wrench. A clean settled run adds nothing; only failures, interruptions and declines speak. Inside, each call keeps its quiet glyph (book for a read, pencil for an edit) and its exit code and time at the end. A call that names one file underlines the name in a muted dotted line; the name opens the file where conversation file links go, and the rest of the row folds (`FileTargetLink`).

The conversation's content uses three sizes and no others. Controls inside the session view (buttons, pickers, menu rows) keep the interface size from [Typography](#typography).

| Step             | Size (at the default 14px)   | Use for                                                         |
| ---------------- | ---------------------------- | --------------------------------------------------------------- |
| `text-reading`   | one larger, 15px on 24px     | Message prose: replies, the user's messages, plans; the draft   |
| `text-sm`        | the interface size, 14px     | Other reading: activity rows, reasoning, cards                  |
| `text-xs`        | two smaller, 12px            | Labels, timestamps, counters, captions, badges, secondary lines |
| `text-chat-code` | the code size, 12px          | Code blocks, diffs, commands, tool output (mono)                |

Message prose sits on 24px lines with 16px between paragraphs (owner, 2026-11-23); headings and tables inside it keep its size. The composer's draft takes the reading size on a proportional 1.4 line (15/21 by default; `composer-draft`, GEN-281), so the caret stays close to the letters. Other text keeps its step's line height; do not loosen it with `leading-relaxed`.

## Typography

One family, few sizes, two weights: hierarchy comes from the text color steps and weight, not from size. Every size derives from two Appearance settings (D-59): the interface size (13–16px, 14 by default, `--ui-font-size`) and the code size (12–14px, 12 by default, `--code-font-size`). Changing them scales every surface together, so never write a size in pixels or rem.

| Role                                                                                        | Size                           | Weight                           |
| ------------------------------------------------------------------------------------------- | ------------------------------ | -------------------------------- |
| Interface text: rows, tabs, menus, buttons, fields, card and dialog titles, settings labels | `text-row`, the base           | normal; emphasis `font-medium`   |
| Message prose: replies, the user's messages, plans; the composer's draft (`composer-draft`) | `text-reading`, one larger     | normal                           |
| Reading: activity rows and cards in the conversation                                        | `text-sm`, the base            | normal                           |
| Meta: times, model, counts, the project on an Activity card, captions, badges, paths        | `text-xs`, two pixels smaller  | normal, in a secondary text step |
| The title of an empty surface, including New session; the app's name atop the sidebar       | `text-title`, six pixels larger | medium                          |

- Sans is the system face (SF Pro on macOS) by default; Appearance → Font offers Geist, which adds a little tracking. Mono is `var(--font-mono)` for paths, code, commands and anything literal, at `text-chat-code` in the conversation and `text-xs` elsewhere; never for interface text.
- `text-row` and `text-sm` are the same size; they stay two names because they are two roles (interface and reading) with different line heights. `text-reading` is one pixel larger, for message prose only.
- Letter-spacing is set globally on `body` from the chosen face; do not override per component.
- Category labels (sidebar sections, panel titles) use `text-label`: the base size, medium, in sentence case like a heading. Nothing sets letter-spacing.
- Two weights: normal and medium. Emphasis an author wrote (Markdown bold and headings in a message) keeps its semibold, marked `ui-check-ignore font-weight`; it is content, not interface.
- No other sizes: not `text-base`, `text-lg` or fixed pixels. A dialog title is `text-row font-medium`. The New session greeting uses one title below the hammerhead.
- In dark mode reading text sits close to white (`--chat-foreground-mix` 94%): readability comes first, quiet comes from the secondary steps.

## Radius and elevation

- Three radii, 4px apart like the spacing: `rounded-md` 8px for every control and row (buttons of every size, fields, menu items, sidebar rows, tabs, chips); `rounded-lg` 12px for surfaces (menus, popovers, cards, inset wells, code blocks, boxes inside a dialog); `rounded-xl` 16px for the panel, the composer and dialogs. Badges and pills are `rounded-full`; small marks `rounded-xs` (4px). Nothing else; `rounded-sm` is not a step.
- Nested shapes are concentric: a surface padded by 4px holds `rounded-md` rows inside `rounded-lg`; padded by 8px, inside `rounded-xl`.
- Three elevation levels: (1) tone, the default: a surface sits one step off the one beneath it ([Surfaces](#surfaces)); (2) `shadow-xs` with an edge for controls (outline buttons, fields) and raised cards; (3) `shadow-floating` for popovers, menus and dialogs. One card may come forward while it is in use, between (2) and (3): the composer holding the draft (`--elevation-lifted`, through `focus-field-within`). A dialog dims and softly blurs the app behind it (`bg-scrim backdrop-blur-xs`). Nothing else adds a shadow.
- Two layers: `z-10` inside a surface, `z-50` for floating surfaces.

The composer is one card (`CardComposer`, [GEN-290](https://linear.app/gencberke/issue/GEN-290)) with a 23px radius
(`rounded-composer`) and 4px padding inside its 1px border, so its corners are
concentric with the 36px circles inside (18 + 4 + 1) at any height. The draft
runs across its top and an empty draft keeps two lines' room; the placeholder
stays on one line and is cut at the card's edge. Attachments and skill pills sit
above the draft in its column, so they share the text's leading edge. A foot row
inside the card holds Attach, the work mode as its glyph and the model chip from
its start, and Send or Stop at its end. Attach and Send or Stop have 36px
circular targets (`size-control-lg`); Attach is a quiet glyph, so Send is the
card's one filled circle. The foot's controls are plain icon and text with no
frame (`composer-track`, D-59): 28px chips in the faint text step that wash and
brighten on hover or while their menu is open. When their labels no longer fit,
every chip drops to its leading icon (the label stays its accessible name), and
the labels return as soon as they fit again; only at the narrowest do the icons
wrap. The same card serves the launch canvas and a Session. The earlier pill
composer (D-57), whose controls sat below the bar, remains only as the
`composer/pill-composer` fixture.

## Controls

Buttons, fields, toggles and one-line rows follow the five control heights
(`--spacing-control-*`). The command palette's 48px search field is the one
target outside them.

| Step          | Height | Role                                                                                                                                                         | `Button` size |
| ------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------- |
| `control-lg`  | 36px   | The one prominent action of a surface; the search field of a command list in a picker                                                                        | `lg`          |
| `control-md`  | 32px   | Standalone actions and forms: dialog footers, request decisions, fields and sidebar rows.                                                      | `default`     |
| `control-sm`  | 28px   | Toolbars and headers: window bar controls and Session tabs, panel headers, launch pickers, notice and settings-row actions. Menu items and transcript lines. | `sm`          |
| `control-xs`  | 24px   | Inside a dense row, or a block's own header or footer: a code block's header and the status bar's icons                                 | `xs`          |
| `control-2xs` | 20px   | Inline with a line of text                                                                                                                                   | `2xs`         |

- Write `h-control-sm`, `min-h-control-sm` or `size-control-xs`, never a raw `h-7`. Controls in one row share a step.
- Controls keep their edge (fields, outline buttons, checkboxes, `Kbd`): it marks something to act on. Surfaces never draw one ([Surfaces](#surfaces)).
- Spacing moves on 4px steps: `1`, `2`, `3`, `4`, `6`, `8` (4 to 32px) for padding, margins and gaps, then `12`, `16`, `24` for page layout. `0.5` and `1.5` (2 and 6px) only between an icon and its label inside a control. A row's inline padding is `px-2` or `px-3`, so text edges line up down the sidebar, a menu and a card. A settings row in its well is the one wider row: `px-4` and at least 52px tall (`min-h-13`), so a label and its description sit beside their control.
- Bars: the window bar, the side panel's header and the status bar (the sidebar's foot) are `h-bar` (36px). Controls on the window bar and the side panel's header take the `sm` step; the status bar holds icons only (`StatusBarIcon`, the `xs` step), each naming its state in its tooltip.
- An icon-only control is an `IconButton`. Its `label` is required: it is the accessible name and the tooltip. `hint` adds a `ShortcutHint` after it.
- A full-width row that acts is a `RowButton`: `wash` in lists, panels and cards, `quiet` for a line of the transcript, `sidebar` on the sidebar, `menu` in a popover that reads as a menu. The caller sets height and padding; hover, pressed, current, focus and disabled come from the primitive.
- Forms: `Field` puts one label size and one gap above a control. `Input` for text, `NativeSelect` (the platform's select with the field's look) for a short list of plain values, `Switch` for on/off, `ToggleGroup` for one of a few named values.
- Each button size sets its own text and icon size; do not size an icon inside a button. `Spinner` follows the button it sits in.
- The fixture `components/ui/controls` shows the scale, the states, fields, rows and surfaces on one page; a new control is right when it could sit in one of its rows unnoticed.
- A command list (`Command`) owns the inset of its rows, grouped or not. The palette's own search field (`CommandInput size="lg"`) is 48px. Its search icon, group headings and the rows' leading marks share one left edge.

## States

One answer per state, on every surface:

| State             | Rule                                                                                                                                                                                                                                                                                                                                        |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Hover             | `bg-accent` on ghost and outline buttons and on rows; a filled button darkens its own fill                                                                                                                                                                                                                                                  |
| Pressed           | `bg-accent-pressed`; buttons also settle by `active:scale-97` where motion is allowed                                                                                                                                                                                                                                                       |
| Current, on, open | `bg-accent` through `data-current="true"`, `aria-pressed` or `data-state="on"`. A trigger stays washed while the menu or popover it opened is showing.                                                                                                                                                                                      |
| Keyboard focus    | `focus-ring` outside the control; `focus-ring-inset` for a row that fills a container which would clip it; `focus-field` for a text field (its edge plus a halo); `focus-field-within` for the composer, a card that is itself the field and holds focus most of the time, so its edge firms up and it comes forward (`--elevation-lifted`) |
| Disabled          | `opacity-50` and no pointer events. A control that cannot act says why, in a tooltip or beside it.                                                                                                                                                                                                                                          |
| Loading           | `Spinner` in place of the control's icon, stepping eight times a second and still under reduced motion; the stationary `WorkingRing` only marks an agent at work                                                                                                                                                                            |

The washes are translucent, so one value reads the same on the canvas, a card, a menu and the sidebar, and takes no opacity modifier. A control that floats over content needs an opaque fill (`secondary`). Never assemble a ring by hand (`focus-visible:ring-*`), and never remove an outline without one of the recipes in its place.

## Motion

- Three durations: `--motion-fast` (120ms) for state feedback, `--motion-base` (160ms) for floating surfaces arriving, `--motion-slow` (240ms) for dialogs and panels. Three curves: `--motion-ease`, `ease-out` for entering, `ease-settle` for a small overshoot (a switch thumb).
- State changes use `transition-control`. One named property (`transition-colors`, `transition-opacity`) is fine; `transition-all` is not.
- Menus, popovers and tooltips arrive with `floating-motion`, from the side they are anchored to. Dialogs use `dialog-motion` over `backdrop-motion`.
- A working Turn is represented by its live content in the conversation. The sidebar and Session popover carry the stationary dashed working ring, one per surface (owner, 2026-11-27; [GEN-282](https://linear.app/gencberke/issue/GEN-282)). Stopping keeps its explicit feedback and settled work has its closing line. Restrict continuous motion to opacity or transform: a moving gradient repaints every frame and cost a quarter of a core in the transparent window (GEN-193).
- Nothing moves at rest except the ocean scene (D-68), and work in progress moves at a low rate, in steps ([GEN-264](https://linear.app/gencberke/issue/GEN-264)): a continuous loop asks WebKit for a frame 60 times a second for as long as it shows, a stepped one only at its steps. `Spinner` turns in eight steps a second (`spin-stepped`); the live "Working for" text of a working Turn, its one working sign, dims in four steps over two seconds (`text-breathe`); a running tool run's sentence stays still. Do not use Tailwind's looping `animate-spin`, `animate-pulse`, `animate-ping` or `animate-bounce`; `pnpm check:ui` rejects them. A waiting Request's label pulses once when it arrives, then rests (`pulse-once`). Under reduced motion every indicator stands still.
- A row whose work is no longer running shows no running mark ([GEN-291](https://linear.app/gencberke/issue/GEN-291)): a call left running when its Turn settled says its outcome is unconfirmed, and a command that outlives its Turn is a background task with the stationary ring.
- A streaming reply is revealed at a steady pace, in steps, and its new text appears without a fade (D-61): an opacity transition on inline text cannot be composited, so WebKit repaints the text every frame. Reduced motion and a hidden window show the reply as it arrives.
- Reduced motion is honored per element: the recipes do it themselves, anything else uses `motion-safe:` or `motion-reduce:`.

## Surfaces

Surfaces separate by tone, as in Capy, and the eye reads the layers without counting lines. Four steps, each a surface sits on the one before it:

| Step   | Token                           | Holds                                                                                                   |
| ------ | ------------------------------- | ------------------------------------------------------------------------------------------------------- |
| Chrome | `sidebar`                       | The sidebar, the window bar and its tabs, the status bar, the margin around the panel                   |
| Panel  | `panel` (`surface-panel`)       | The conversation, the side panel, the settings pages                                                    |
| Raised | `card`, `popover`, the composer | Cards that ask for something, menus, popovers, dialogs, the composer                                    |
| Inset  | `inset` (`surface-inset`)       | Wells inside a surface: code, output, a diff, a plan, a settings group, a list or a box inside a dialog |

- A surface differs from the one beneath it by one step, never by a box. `pnpm check:ui` rejects a bare `border` or `divide-*` in a composite (`box`); primitives and fixture files are exempt, so a fixture's own frame proves nothing about this rule.
- A line is drawn in five places only: a one-sided rule where two areas of the same tone meet (the side panel beside the conversation, a sticky header over content scrolling under it); the header and row rules of a Markdown table on the canvas, which has no well to hold its rows apart; a quiet rail on the left that marks nesting (the calls of a tool run, a request's receipt, a Markdown blockquote); an edge on a floating surface or a control; and attention (a pending request, an error, a drop target).
- A filled control never sits on a surface of its own tone. An action inside a well or a card is an `outline` button; a track (a segmented choice, an off switch) is a translucent tint, so it stays a step above whatever holds it.
- Rows inside a well are separated by space, not rules.

| Recipe                    | Use for                                                                                                                                                                                                                                         |
| ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `surface-floating`        | Menus, popovers, pickers and the slash menu                                                                                                                                                                                                     |
| `surface-card`            | A card raised off the panel: a pending request, a setup prompt. Its edge shows in light only, where card and panel share a tone; a border color class (`border-agent-question`) turns it into an attention edge.                                |
| `surface-glass`           | The composer and the task and queue trays on top of it: an opaque pane with a light top rim, liquid glass the transcript blurs through while the window is translucent (`data-composer-glass`). Nothing else. Inside the queue tray each message is a `surface-inset` well, so rows read apart from each other and from the composer. |
| `text-fade`               | One line of text that fades out at its end instead of an ellipsis: sidebar titles, project names, an Activity card's Project line and latest Turn                                                                                                |
| `history-fade`            | Content that fades out at its foot instead of being cut: the transcript's scroller under the composer, a folded plan                                                                                                                            |
| `surface-inset`           | A well one step below its surface, with no edge: code, a command and its output, a diff, a plan, a settings group, a list or a box inside a dialog or card. `BlockHeader` (`components/session-timeline`) is its title row in the conversation. |
| `menu-item`, `menu-label` | Every row and group heading of a menu, picker or command list                                                                                                                                                                                   |
| `sidebar-row`             | A selectable row on the sidebar surface                                                                                                                                                                                                         |
| `surface-panel`           | The inset panel of the shell and of the settings page (`AppShell`, `SettingsPage`); nothing else. With `data-translucent` it lets the window material through, in the shell and in Settings alike (D-59).                                   |
| `HammerheadArt`           | The app's mark: the still ASCII hammerhead (`components/brand`), above the New session greeting                                                                                                                                          |
| `text-label`              | Category labels                                                                                                                                                                                                                                 |

A menu row with a second line (a description under its label) takes `py-1.5`; its leading icon is quiet and sits on the first line. The chosen row of a menu or picker carries a trailing check (`text-current`), as strong as its label. A box inside a dialog or a card (a path, a file list, a log) is `surface-inset`. Floating surfaces sit 6px from their trigger, the primitives' default; do not pass another offset.

## Components

- Adding a primitive: run `pnpm dlx shadcn@latest add <name>` in `apps/desktop`, then check the result. The CLI may import `cn` from a package called `cn` and install it: point the import at `@/lib/class-names` and remove the package. Replace `shadow-md` and `shadow-lg` with `shadow-floating`, and any raw color or radius with a token. Then put it on the system: the control step its role calls for, the [state](#states) and focus recipes, `transition-control`, and `menu-item` / `floating-motion` where it is a menu or floating surface. Show it in the `components/ui/controls` fixture. `pnpm check:ui` skips `components/ui/`, so this step is not checked for you.
- Use a primitive from `components/ui/` before anything custom. Never reimplement headless behavior; extend the wrapper. Keep `data-slot` on roots, merge with `cn()` passing the caller's `className` last, use CVA for variants.
- Buttons: `default` is the single affirmative action; `secondary` sits next to it; `outline` for toolbar and standalone; `ghost` for row triggers (an icon-only control is an `IconButton`); `link` inline in prose; `destructive` never for Cancel.
- Use the local `Tooltip` for icon labels, `DropdownMenu` for click menus, `ContextMenu` for right-click menus, `Popover` for click-revealed forms and pickers, `Dialog` for blocking decisions only, `Command` in `Popover` for search, and `NativeSelect` for short plain lists. See [Controls](#controls) for other form controls. Do not style one primitive to act like another.
- Examples for future additions include `HoverCard` for rich previews, `Sheet` for edge panels, `Select` for list pickers, `sonner` for transient confirmations, and inline text with `Badge` for persistent status. These examples would require adding a primitive to `components/ui/`.
- Icons: import them only from `components/ui/icons`. They come from Codex's public icon set, `@openai/apps-sdk-ui` ([D-67](../decisions.md#d-67-codexs-icon-family-replaces-lucide)), and take the text color. One role has one icon everywhere: reuse the icon its neighbours use for the same thing, and add a new glyph to that module rather than importing a library. Four Lucide icons with no counterpart are kept there: the loading ring, line wrap, keep awake and a linked worktree. The plain chevrons are the `Md` variants and a checkmark is `CheckLg`, which match the optical size of the rest. `size-4` in rows, menus and controls from the `sm` step up; the button scale sets 3 and 3.5 px less for its `2xs` and `xs` steps, and a transcript line's icon is `size-3.5`. Do not size an icon inside a button. Loading is `Spinner` from `components/ui/spinner`, never a hand-spun icon.
- Tooltips only name unlabeled controls; never carry critical messages. A tooltip opens on hover and on keyboard focus, not when the app itself moves focus to the control.
- Keys are drawn with `Kbd`; a shortcut next to a tooltip's label goes in `TooltipHint`.
- Approval requests from an agent (run a command, edit a file) are trust decisions: one shared approval component, never restyled per provider.

## UX rules

- UI copy is English.
- Copy must not overclaim. Never imply the app did, decided or observed something without real state behind it. Neutral process language while pending; result verbs only for actual results. No filler ("please", "simply", "just").
- Match in-flight feedback to duration: under 100 ms none; up to 1 s disabled only; 1 to 3 s disabled plus spinner or label swap; longer shows stage labels or progress. Reserve space for label and icon swaps.
- Adjacent components in the same flow share icons, shortcut conventions and submit semantics.
- Cancel, Dismiss, Close and Discard are quiet: ghost, no color, no shortcut chip. Esc still works.
- Primary action obvious; default focus on the likely field; Enter submits, Esc backs out.
- Respect reduced motion per element (`motion-reduce:`).
- Missing data shows a direct action to get it. Toasts for transient results; inline persistent errors when the user must read, retry or act.
- Shortcuts: `metaKey` on macOS, `ctrlKey` elsewhere; labels show the binding the platform actually uses. Every binding lives in `lib/shortcuts.ts`; show one with `ShortcutHint`, never a typed label.

## Appearance options

Light and dark modes, one Transparency choice for the whole window (Off, 40%, 60% or 80%; D-66), six color themes in each mode (Neutral, Warm, Cool, Midnight, Forest, Graphite) with a Standard or High contrast, the Text settings of [Typography](#typography), and Motion (System, Full or Reduced). The agreed design is in [surfaces](surfaces.md).

- **Themes are token values.** The root carries `.dark`, `data-palette` and `data-contrast`. Warm, Cool, Midnight and Forest reuse Neutral's lightness steps with one hue and two chroma amounts per mode (`--tint-hue`, `--tint-surface`, `--tint-text` in `main.css`), so every derived token (washes, chat and sidebar) and every contrast ratio follows; Midnight and Forest add one restrained accent, the focus ring and links (`--ring`, `--text-link`). Graphite is Neutral at its extremes: black and white with a deeper chrome. High contrast sets reading text to full strength and strengthens secondary text and dividers in every theme. The chrome stays one step darker than the panel in every theme (D-59). Never style a component per theme; a theme that needs a new value gets a token.
- **Transparency is a surface opacity.** The window draws one native material (the system's sidebar material, `NSVisualEffectView`; Liquid Glass was retired in D-66); the root carries `data-window-material` (`medium`, `high` or `max`) and the page stays unpainted. `AppShell` and `SettingsPage` paint their chrome and panel with `--translucent-sidebar` and `--translucent-conversation` for the chosen level (40%, 60% or 80% chrome transparency, with the conversation kept more opaque for contrast; its layer sits on the chrome's tint, so `--translucent-conversation` is set thinner than the opacity it reaches), mark them `data-translucent`, and the composer turns to glass. Secondary text inside a translucent surface is stronger than on an opaque one. Settings follows the choice over the blurred app; menus and other dialogs stay opaque.
- **Motion is a root attribute.** Full is the default and keeps animations on with macOS Reduce motion enabled. System follows macOS. Full and Reduced set `data-motion` on the root, which the `motion-safe:` / `motion-reduce:` variants, the recipes and `motionReduced()` honor. Use those variants and the shared function to respect the active choice.
- **Contrast holds in every theme:** 4.5:1 for text, 3:1 for marks and the focus ring, on the opaque surfaces and over a busy desktop.

## Verifying UI work

Each composite ships with a fixture (`<name>.fixture.tsx`) that renders it with fixed data in each meaningful state. A UI change is verified by rendering the fixture in light and dark and looking at it, not by reading the diff.

- **Writing a fixture.** Put `<name>.fixture.tsx` next to the component. Each named export, wrapped in `defineFixture` from `@/fixtures/define-fixture`, is one state. Name exports after the state they show. The gallery lists them alphabetically, not in source order.
- **Opening the gallery.** Run `pnpm fixtures` in `apps/desktop`. The URL carries the selection (`/fixtures.html?file=components/ui/button&theme=dark`, plus `&palette=warm` or `&palette=cool` for a color theme), so a state can be reopened or captured directly.
- **Checking motion.** The gallery's Motion switch cycles through `system`, `full` and `reduced` (`&motion=full` in the URL). Check an animated composite at both `full` and `reduced`, whatever the machine's own setting. Use the `motion-safe:` and `motion-reduce:` variants, which honor this override, and `motionReduced()` from `@/lib/motion-preference` in code.
- **Checking the system.** `pnpm check:ui` reads every class name under `apps/desktop/src` and rejects what this guide forbids: raw colors and arbitrary values, off-scale and off-rhythm spacing, boxes drawn by hand, raw control heights, hand-built focus rings, bare elements where a primitive exists, hand-spun spinners, extra sizes, radii, shadows, weights and layers. It is part of `pnpm check`. A line that must break a rule says why, on the line or the one above it: `// ui-check-ignore raw-button: the thumbnail itself is the control`. The check reads text; it cannot judge a design.
- **Comparing pictures.** `node scripts/ui-capture.mjs --out artifacts/ui-capture/before` captures every fixture state in light and dark; run it again after the change (`--only <part of a fixture path>` narrows it; `--palettes neutral,warm,cool` adds the color themes) and compare the two folders. These are Chrome pictures of a design against itself. They are not parity evidence for the connected app ([UI parity](../workflows/ui-parity.md)).

## When this guide is silent

1. Follow the closest sibling in `apps/desktop/src/components/`.
2. Check `components/ui/` for a primitive that already encodes the pattern.
3. Check the [Capy appearance study](capy-appearance-study.md) for the frame and the layering, and `orca-reference/` for the reasoning behind a control-level rule. It is an unchanged upstream copy, so where it differs from this guide this guide wins: its loading icon, hand-built focus rings, hover washes, label tracking, elevation levels and button sizes are replaced by [Controls](#controls), [States](#states) and [Surfaces](#surfaces). Its file paths, lint commands and Orca-only surfaces (worktree sidebar, settings shell, Monaco, plugin themes, SSH latency) do not apply.
4. If a token question, `main.css` is canonical: use what is there or add a token in both light and dark.
5. Otherwise build the closest thing from existing tokens and primitives and list the choice on the issue for the owner ([UI parity](../workflows/ui-parity.md)). Ask first only before introducing a pattern or look that nothing above covers.

## Planned sidebar views

- **Project view:** list sessions under their respective projects; projectless sessions follow the project groups in a Recents section (D-37).
- **Activity view:** offer ordering by last activity or by attention. Last-activity ordering uses date groups such as Today and Yesterday; working sessions appear separately while running, then return to their date group. Attention ordering uses Needs you, Working and Recent sections, with errors ahead of pending approvals within Needs you; other priority details remain open.

The chosen Activity switch and status bar anatomy are in [surfaces](surfaces.md). Resource measurement and keep-awake remain unresolved inventory dependencies; the design alone does not authorize them. Mark Sessions that need attention or have completed work in the sidebar.
