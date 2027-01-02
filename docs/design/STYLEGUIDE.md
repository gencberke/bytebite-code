# ByteBite Code UI Style Guide

Rules for every UI change. Token values live in `apps/desktop/src/styles/main.css` (canonical); this file documents roles and rules, not values.

The darker chrome surrounds one inset work panel. The hammerhead, restrained
color and hierarchy by tone give ByteBite Code its identity. Use this guide
for shared rules and [surfaces](surfaces.md) for decisions about one view.

## Principles

The system exists so that the next screen already looks like the rest without anyone choosing a value. Every rule below follows from one of these; when a rule seems not to fit, go back to them.

1. **The work is the content; the app recedes.** ByteBite Code frames a conversation and what an agent does. The chrome is darker and quieter than the panel that holds the work, and color only marks state.
2. **Tone before line.** Layers separate by a step of tone (chrome, panel, raised, inset), so the eye reads depth without counting boxes. A line appears only where tone cannot do the job ([Surfaces](#surfaces)).
3. **Few values, used everywhere.** Four type sizes and two weights; three radii (plus `full` for pills and `xs` for small marks); spacing on the 4px grid; five control heights, with the palette's search field the one exception. Hierarchy comes from the text color steps and position, not from new sizes. A value the system lacks becomes a token, never a one-off.
4. **The role decides the value.** A control's height, a surface's radius and a row's padding follow from what it is (a toolbar control, a surface, a list row), so neighbours line up on their own.
5. **Truthful and calm.** Feedback matches real state and real duration; motion is short, has a purpose and honors reduced motion; nothing moves for decoration except New session's scene, which a reader may also turn on beside conversations (D-68, D-98).
6. **Checked, not remembered.** `pnpm check:ui` enforces the mechanical part, a reference shows affected states in light and dark, and the [parity workflow](../workflows/ui-parity.md) compares the real app with it.

## Identity

Monochrome and quiet. Neutral grays carry the chrome; color is reserved for state (focus ring, destructive, agent status, diff) and for code syntax and diagram series in content. The app frames a conversation and the work an agent does, so its own chrome should recede. When in doubt:

- Reach for a step of tone before a line, and `muted` / `accent` before color.
- Reach for a CSS variable before a hex value.
- Reach for a `components/ui/` primitive before custom CSS.

Two exceptions identify providers and the app itself.

- Use the model maker's original mark (OpenCode uses its own). Appearance → Provider colors is on by default. Use the full-color Antigravity mark, coral Claude, a theme-contrasting OpenAI mark and the two-tone OpenCode mark. Provider series match across the app: Antigravity blue, Claude coral, foreground for Codex and gray for OpenCode. When off, marks inherit text color and provider series use distinct chart grays. Keep critical limit warnings visible in both modes.
- The field behind New session's scenes, such as the ocean's light, `--ocean-water`, used by the scenes alone: the theme's accent ([D-102](../decisions.md#d-102-three-colors-and-text-by-area), after [D-68](../decisions.md#d-68-the-ocean-scene-replaces-the-turn-sketch-behind-new-session)).

The hammerhead is monochrome in the app and on its icon.

- New session shows the scene chosen in Settings → Scene, the ocean by default ([D-98](../decisions.md#d-98-new-session-offers-five-scenes)). The ocean (D-68): the water's light and the swimmers in characters on one canvas, quiet around the greeting and composer, moving at 8 frames a second under the Motion setting and resting while a dialog covers the draft. Where WebGL 2 is missing, the text-colored glow and dot grid stand in. First run shows the same scene beside its steps ([D-88](../decisions.md#d-88-the-first-run-opens-beside-the-ocean-scene)); the Turn sketch stands in for it there and on New session.
- The app icon uses the high-contrast Akıntı artwork ([D-87](../decisions.md#d-87-the-high-contrast-hammerhead-icon)). Keep both eyes inside the tile. The source is `apps/desktop/src-tauri/icons/AppIcon.icon`. On macOS with Xcode, run `node scripts/build-app-icon.mjs` to refresh the catalog, ICNS, window PNG and gallery previews, then `node scripts/build-windows-icon.mjs` to refresh the Windows ICO.
- A Project is marked by a monochrome folder in a secondary text step, open while its group shows its Sessions (after Codex, owner 2026-11-23); Projects carry no color or initials.

## Layers

| Layer      | Lives in                                 | Rule                                                                                                                                          |
| ---------- | ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| Tokens     | `apps/desktop/src/styles/main.css`       | The only place a raw color, font size, radius or shadow is defined                                                                            |
| Primitives | `apps/desktop/src/components/ui/`        | shadcn (`new-york`, neutral, CSS variables) and the app's own (`IconButton`, `RowButton`, `Field`, `Kbd`, `PendingIcon`); no product knowledge |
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
| `sidebar*`                         | The window chrome: the sidebar with the window's controls, the status bar, the margin around the first run's panel | Any surface inside the main frame      |
| `panel`                            | The main frame: the tabs, the conversation, the side panel and the settings pages; the first run's inset panel | The chrome                             |
| `editor-surface`                   | Diff and code viewer panes                                                                               | App chrome                             |
| `agent-working`, `agent-question`  | Agent run state: working, waiting on the user                                                            | Generic warning or emphasis            |
| `status-success`, `status-warning` | Result and needs-attention states                                                                        | Decoration                             |
| `git-decoration-*`, `diff-*`       | Git status and diff lines                                                                                | Any other state                        |
| `syntax-*`                         | Keywords, types, functions, strings, numbers and constants in the file viewer and reply code, plus diagram series. Each keeps 4.5:1 on the editor surface and a highlighted line | Chrome, state, the transcript's tool icons |
| `chart-1` … `chart-4`              | Chart series and legends (the Usage page): steps of the text color, strongest first                      | State, surfaces, text                  |

List rows: idle transparent, hover `bg-accent`, the persistent current row is `bg-accent` plus `data-current="true"`. Never invent a "selected" color. `RowButton` carries these states ([Controls](#controls)).

The chrome is the exception. The sidebar sits on it (`bg-sidebar`), a step darker than the panel in light and dark, and its rows use the `sidebar-row-*` tokens:

- Hover: `bg-sidebar-row-hover`.
- Current row (`data-current="true"`): a soft fill, `bg-sidebar-row-current`, with no border or shadow. A Session tab sits on the main frame, so it takes `accent` like any other row there.

The shared shape lives in `components/session-list/session-surface.tsx`.

Sidebar structure is drawn by two composites in `components/session-list/session-list-groups.tsx`: `SessionSection` (a sentence-case heading, an optional action such as New session at its end, and space above; no rule between sections) and `ProjectGroup` (project header; its rows take `underProject` so titles start where the project name starts). Build sidebar lists from them rather than spacing headers by hand.

Sidebar text has four steps:

| Step      | Token                               | Use for                                                                                                       |
| --------- | ----------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Primary   | `text-sidebar-foreground`           | Session titles and project names, at one size and weight. Unread titles are `font-medium`, not brighter.      |
| Secondary | `text-sidebar-secondary-foreground` | Section labels (as category labels), counts, the harness mark, the details of a Compact card.   |
| Faint     | `text-muted-foreground`             | The latest-turn preview; a card's computer while online; the Project and age on the current card.             |
| Faintest  | `text-sidebar-faint`                | The Project, age and an offline computer on an Activity card. It equals Faint at High and Max transparency.   |

## Chat surface

The session view is the product's main surface and has its own token family (`chat-*`), derived from `background` and `foreground` by mix ratios.

- Primary text on the chat canvas: `text-chat-foreground`; titles and emphasis: `text-chat-foreground-strong`; secondary rows and labels: `text-chat-foreground-faint`. Do not soften `text-foreground` by hand (`text-foreground/85`).
- `text-foreground` and `text-muted-foreground` are for text on a lifted surface inside the chat (cards, menus, composer docks).
- Surfaces: `chat-user-surface` for user messages, `chat-code-surface` for code blocks, `chat-inline-code-surface` for inline code, `chat-composer-surface` for the composer.
- State on the canvas: `text-chat-warning`, `text-chat-diff-added`, `text-chat-diff-removed`, `text-chat-unread`. Never raw palette colors (`text-yellow-500`).
- A line of the transcript (a disclosure row, the Turn line) answers the pointer with its text and chevron only, so the conversation stays calm (`RowButton variant="quiet"`). Controls, and rows inside a card or panel, wash with `hover:bg-accent`.
- Prose column is capped at `--chat-content-max-width`.
- A notice the user must read or act on is a `TonedNotice`: a warning in a `surface-inset` well, an error with an attention edge; a title, its body in the faint step, then `sm` actions (outline, with a ghost Dismiss), and raw provider output behind Details. The provider version, provider status, storage and interrupted-Turn notices all use it; the provider status notice takes the version notice's place above the composer. A passing note between Items, such as a model switch, is a one-line faint `PlainNotice`.
- The queue tray (`QueuedMessages` inside `ComposerTray`): a `surface-card` tray holding a `bg-inset` list with a header row (count and fold control) and one `bg-card` row per message: its text at `text-sm` clamped to two lines, images as `size-8` thumbnails, captured settings on one `text-chat-foreground-faint` line, and error captions in `text-destructive`. The list is bounded (`max-h-72`) and scrolls.
- A Turn is headed by one quiet line at the reply's left edge, "Worked for 22s · GPT-6.2 · 18k tokens" with its disclosure chevron, in `text-chat-foreground-faint` (failed: `text-destructive`); no rules frame it (`TurnLine`, D-62). It starts exactly where the reply's text does. In the GPUI app the harness mark leads it, live or settled, as quiet as the line (owner, 2027-01-02). A finished Turn has no status mark; only a failed or limited one does (owner, 2026-12-26). Model and tokens join once the Turn settles; the count is short ("905k tokens"), and pointing at it gives the exact cached input, new input and output.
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

### Native conversation width

Settings → Appearance → Text sets the maximum column for an open conversation
and its composer. Narrow, Default and Wide use 608, 736 and 1024 logical
pixels. Each pane fits within the room left by the sidebar, docked panels and
Turn marks. New session keeps its greeting layout.

## Typography

One family, few sizes, two weights: hierarchy comes from the text color steps and weight, not from size. Every size derives from three Appearance settings ([D-102](../decisions.md#d-102-three-colors-and-text-by-area)): the interface size (10–17px, `--ui-font-size`), the conversation size (10–20px, `--conversation-font-size`), both 14 by default, and the code size (10–18px, 12 by default, `--code-font-size`). `data-text-area="conversation"` marks the Session view and New session, where the same text steps follow the conversation's size and face. Never write a size in pixels or rem.

| Role                                                                                        | Size                           | Weight                           |
| ------------------------------------------------------------------------------------------- | ------------------------------ | -------------------------------- |
| Interface text: rows, tabs, menus, buttons, fields, card and dialog titles, settings labels | `text-row`, the base           | normal; emphasis `font-medium`   |
| Message prose: replies, the user's messages, plans; the composer's draft (`composer-draft`) | `text-reading`, one larger     | normal                           |
| Reading: activity rows and cards in the conversation                                        | `text-sm`, the base            | normal                           |
| Meta: times, model, counts, the project on an Activity card, captions, badges, paths        | `text-xs`, two pixels smaller  | normal, in a secondary text step |
| The title of an empty surface, including New session; the app's name atop the sidebar       | `text-title`, six pixels larger | medium                          |

- Sans is the system face (SF Pro on macOS) by default; Appearance → Text offers Geist, which adds a little tracking, and a serif for the conversation. Code can use the earlier mono face (Menlo, Consolas or DejaVu Sans Mono). Mono is `var(--font-mono)` for paths, code, commands and anything literal, at `text-chat-code` in the conversation and `text-xs` elsewhere; never for interface text.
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
composer (D-57), whose controls sat below the bar, was retired with its
fixture (D-75).

The native app's message box ([D-116](../decisions.md#d-116-the-message-has-the-box-to-itself))
has a 16px radius and 5px padding inside its 1px border around a 36px track. Attach
is a 36px target and Send or Stop a 32px circle; both stay on the draft's last line.
The settings line is 28px high, 6px under the box, in the same chips.

## Controls

Buttons, fields, toggles and one-line rows follow the five control heights
(`--spacing-control-*`). The command palette's 48px search field is the one
target outside them.

| Step          | Height | Role                                                                                                                                                         | `Button` size |
| ------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------- |
| `control-lg`  | 36px   | The one prominent action of a surface; the search field of a command list in a picker                                                                        | `lg`          |
| `control-md`  | 32px   | Standalone actions and forms: dialog footers, request decisions, fields and sidebar rows.                                                      | `default`     |
| `control-sm`  | 28px   | Toolbars and headers: the window's controls and Session tabs, panel headers, launch pickers, notice and settings-row actions. Menu items and transcript lines. | `sm`          |
| `control-xs`  | 24px   | Inside a dense row, or a block's own header or footer: a code block's header and the status bar's icons                                 | `xs`          |
| `control-2xs` | 20px   | Inline with a line of text                                                                                                                                   | `2xs`         |

- Write `h-control-sm`, `min-h-control-sm` or `size-control-xs`, never a raw `h-7`. Controls in one row share a step.
- Controls keep their edge (fields, outline buttons, checkboxes, `Kbd`): it marks something to act on. Surfaces never draw one ([Surfaces](#surfaces)).
- Spacing moves on 4px steps: `1`, `2`, `3`, `4`, `6`, `8` (4 to 32px) for padding, margins and gaps, then `12`, `16`, `24` for page layout. `0.5` and `1.5` (2 and 6px) only between an icon and its label inside a control. A row's inline padding is `px-2` or `px-3`, so text edges line up down the sidebar, a menu and a card. A settings row in its well is the one wider row: `px-4` and at least 52px tall (`min-h-13`), so a label and its description sit beside their control.
- Bars: the main frame's top row, the sidebar's controls beside it, the side panel's header and the status bar (the sidebar's foot) are `h-bar` (36px). Controls on the main frame's row and the side panel's header take the `sm` step; the status bar holds icons only (`StatusBarIcon`, the `xs` step), each naming its state in its tooltip.
- An icon-only control is an `IconButton`. Its `label` is required: it is the accessible name and the tooltip. `hint` adds a `ShortcutHint` after it.
- A full-width row that acts is a `RowButton`: `wash` in lists, panels and cards, `quiet` for a line of the transcript, `sidebar` on the sidebar, `menu` in a popover that reads as a menu. The caller sets height and padding; hover, pressed, current, focus and disabled come from the primitive.
- Forms: `Field` puts one label size and one gap above a control. `Input` for text, `NativeSelect` (the platform's select with the field's look) for a short list of plain values, `Switch` for on/off, `ToggleGroup` for one of a few named values that should stay in view, such as a view's tabs.
- Settings rows use one control per kind ([D-100](../decisions.md#d-100-settings-uses-one-control-per-kind-and-a-page-per-area)): `ChoiceRow` for one of several values, `SwitchRow` for on/off, `outline` buttons at `sm` for actions, always at the row's right edge. A choice opens from a `SelectButton`, one width whatever it says; a picker of its own uses the same button. No segmented choice or `NativeSelect` in a settings row.
- Each button size sets its own text and icon size; do not size an icon inside a button. `PendingIcon` follows the button it sits in.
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
| Loading           | Name the operation in the label and use a static `PendingIcon` in the icon slot. Tool lines already name the action.                                                                                                                                                                            |

The washes are translucent, so one value reads the same on the canvas, a card, a menu and the sidebar, and takes no opacity modifier. A control that floats over content needs an opaque fill (`secondary`). Never assemble a ring by hand (`focus-visible:ring-*`), and never remove an outline without one of the recipes in its place.

## Motion

### Native desktop

GPUI resolves System, Full and Reduced once for the whole app. Read
`cx.reduce_motion()` before starting **and** continuing an effect. Reduced
shows the final state immediately, including a steady text caret, a still
frame of animated images and scenes, and all received reply text. Input,
scrolling by hand, elapsed time and incoming events still update the UI.

| Full motion | When frames are needed |
| --- | --- |
| Menus and popovers, dialogs and sidebar overlays | On entry or exit, 160 ms for floating surfaces and 240 ms for panels and dialogs |
| Switches, scroll feedback and media controls | During the interaction or its short transition |
| Effort preview | On a selection, up to 12 steps at 85 ms |
| Reply reveal and fading text edge | While displayed text catches up and the last characters settle |
| Focused text caret | Blink until five seconds of inactivity |
| Animated attachments | At the image's frame delays, no faster than one frame per 20 ms |
| Scene | At 8 fps while visible and active, resting under a covering surface |

### Web desktop

- Three durations: `--motion-fast` (120ms) for state feedback, `--motion-base` (160ms) for floating surfaces arriving, `--motion-slow` (240ms) for dialogs and panels. Three curves: `--motion-ease`, `ease-out` for entering, `ease-settle` for a small overshoot (a switch thumb).
- State changes use `transition-control`. One named property (`transition-colors`, `transition-opacity`) is fine; `transition-all` is not. A control that opens sideways in its row uses `transition-reveal`.
- Menus, popovers and tooltips arrive with `floating-motion`, from the side they are anchored to. Dialogs use `dialog-motion` over `backdrop-motion`.
- [GEN-316](https://linear.app/gencberke/issue/GEN-316) keeps the live Turn duration left-aligned and still, with no leading icon. The current tab's working dot scales down and back once over 420 ms (`work-arrival`). Its ring, sidebar marks and background tasks stay still. A waiting Request's label pulses once on arrival (`pulse-once`). Reduced motion disables both signals.
- Keep progress feedback static after arrival. Do not rotate loaders, blink text or animate gradients. A moving gradient repainted every frame and cost a quarter of a core in the transparent window (GEN-193). Apart from the scene (D-68, D-98), nothing moves at rest.
- A row whose work is no longer running shows no running mark ([GEN-291](https://linear.app/gencberke/issue/GEN-291)). A call left running when its Turn settled says its outcome is unconfirmed. A command that outlives its Turn is a background task with the stationary ring.
- A streaming reply is revealed at a steady pace, in steps, and its new text appears without a fade (D-61): an opacity transition on inline text cannot be composited, so WebKit repaints the text every frame. Reduced motion and a hidden window show the reply as it arrives.
- Reduced motion is honored per element: the recipes do it themselves, anything else uses `motion-safe:` or `motion-reduce:`.

## Surfaces

Surfaces separate by tone, and the eye reads the layers without counting lines. Four steps, each a surface sits on the one before it:

| Step   | Token                           | Holds                                                                                                   |
| ------ | ------------------------------- | ------------------------------------------------------------------------------------------------------- |
| Chrome | `sidebar`                       | The sidebar with the window's controls, the status bar, the margin around the first run's panel |
| Panel  | `panel` (`surface-frame`, `surface-panel`) | The main frame with its tabs and the conversation, the side panel, the settings pages |
| Raised | `card`, `popover`, the composer | Cards that ask for something, menus, popovers, dialogs, the composer                                    |
| Inset  | `inset` (`surface-inset`)       | Wells inside a surface: code, output, a diff, a plan, a settings group, a list or a box inside a dialog |

- A surface differs from the one beneath it by one step, never by a box. `pnpm check:ui` rejects a bare `border` or `divide-*` in a composite (`box`); primitives and fixture files are exempt, so a fixture's own frame proves nothing about this rule.
- A line is drawn in five places only: a one-sided rule where two areas of the same tone meet (the side panel beside the conversation, two panes of a split, a sticky header over content scrolling under it); the header and row rules of a Markdown table on the canvas, which has no well to hold its rows apart; a quiet rail on the left that marks nesting (the calls of a tool run, a request's receipt, a Markdown blockquote); an edge on a floating surface or a control; and attention (a pending request, an error, a drop target).
- A filled control never sits on a surface of its own tone. An action inside a well or a card is an `outline` button; a track (a segmented choice, an off switch) is a translucent tint, so it stays a step above whatever holds it.
- Rows inside a well are separated by space, not rules.

| Recipe                    | Use for                                                                                                                                                                                                                                         |
| ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `surface-floating`        | Menus, popovers, pickers and the slash menu                                                                                                                                                                                                     |
| `floating-card`           | A card that rests over the window with a gap around it: the sidebar while it peeks, and the Session details where they lie over the conversation. Beside it the native app gives the details no surface ([D-112](../decisions.md#d-112-session-details-stand-on-the-main-frame)); `details-glass` is what the Tauri app keeps |
| `surface-card`            | A card raised off the panel: a pending request, a setup prompt. Its edge shows in light only, where card and panel share a tone; a border color class (`border-agent-question`) turns it into an attention edge.                                |
| `surface-glass`           | The composer and the docked task tray on top of it: an opaque pane with a light top rim, liquid glass the transcript blurs through while the window is translucent (`data-composer-glass`). Nothing else. The shared request/queue tray (`ComposerTray`) sits on `surface-card` with a `bg-inset` queue list and `bg-card` rows so entries read apart from each other and from the composer. |
| `text-fade`               | One line of text that fades out at its end instead of an ellipsis: sidebar titles, project names, an Activity card's Project line and latest Turn                                                                                                |
| `history-fade`            | Content that fades out at its foot instead of being cut: a folded plan                                                                                                                            |
| `transcript-fade` | The transcript's scroller away from its end: it fades under the main frame's top row and under the composer |
| `surface-inset`           | A well one step below its surface, with no edge: code, a command and its output, a diff, a plan, a settings group, a list or a box inside a dialog or card. `BlockHeader` (`components/session-timeline`) is its title row in the conversation. |
| `menu-item`, `menu-label` | Every row and group heading of a menu, picker or command list                                                                                                                                                                                   |
| `sidebar-row`             | A selectable row on the sidebar surface                                                                                                                                                                                                         |
| `surface-frame` | The window's main frame, the side panel and the Settings page (`AppShell`), flush with the window's edges; nothing else. With `data-translucent` it lets the window material through |
| `surface-panel`           | The inset panel of the first run; nothing else.                                   |
| `HammerheadArt`           | The app's mark: the still ASCII hammerhead (`components/brand`), above the New session greeting                                                                                                                                          |
| `text-label`              | Category labels                                                                                                                                                                                                                                 |

A menu row with a second line (a description under its label) takes `py-1.5`; its leading icon is quiet and sits on the first line. The chosen row of a menu or picker carries a trailing check (`text-current`), as strong as its label. A box inside a dialog or a card (a path, a file list, a log) is `surface-inset`. Floating surfaces sit 6px from their trigger, the primitives' default; do not pass another offset.

## Components

- Adding a primitive: run `pnpm dlx shadcn@latest add <name>` in `apps/desktop`, then check the result. The CLI may import `cn` from a package called `cn` and install it: point the import at `@/lib/class-names` and remove the package. Replace `shadow-md` and `shadow-lg` with `shadow-floating`, and any raw color or radius with a token. Then put it on the system: the control step its role calls for, the [state](#states) and focus recipes, `transition-control`, and `menu-item` / `floating-motion` where it is a menu or floating surface. Show it in the `components/ui/controls` fixture. `pnpm check:ui` exempts `components/ui/` from primitive-usage and surface rules (while still checking token, scale, type, radius, elevation and transition rules), so check those steps yourself.
- Use a primitive from `components/ui/` before anything custom. Never reimplement headless behavior; extend the wrapper. Keep `data-slot` on roots, merge with `cn()` passing the caller's `className` last, use CVA for variants.
- Buttons: `default` is the single affirmative action; `secondary` sits next to it; `outline` for toolbar and standalone; `ghost` for row triggers (an icon-only control is an `IconButton`); `link` inline in prose; `destructive` never for Cancel.
- Use the local `Tooltip` for icon labels, `DropdownMenu` for click menus, `ContextMenu` for right-click menus, `Popover` for click-revealed forms and pickers, `Dialog` for blocking decisions only, `Command` in `Popover` for search, and `NativeSelect` for short plain lists. See [Controls](#controls) for other form controls. Do not style one primitive to act like another.
- Examples for future additions include `HoverCard` for rich previews, `Sheet` for edge panels, `Select` for list pickers, `sonner` for transient confirmations, and inline text with `Badge` for persistent status. These examples would require adding a primitive to `components/ui/`.
- Icons: import them only from `components/ui/icons`. They come from Codex's public icon set, `@openai/apps-sdk-ui` ([D-67](../decisions.md#d-67-codexs-icon-family-replaces-lucide)), and take the text color. One role has one icon everywhere: reuse the icon its neighbours use for the same thing, and add a new glyph to that module rather than importing a library. Line wrap, keep awake and a linked worktree use Lucide. The circled lock and pause share the task icon grid. The plain chevrons are the `Md` variants and a checkmark is `CheckLg`, which match the optical size of the rest. `size-4` in rows, menus and controls from the `sm` step up; the button scale sets 3 and 3.5 px less for its `2xs` and `xs` steps, and a transcript line's icon is `size-3.5`. Do not size an icon inside a button. Use the static `PendingIcon` for a wait and `ActivityMark` for a Session or task state.
- Filled icons mean state ([D-104](../decisions.md#d-104-state-marks-are-filled)): a Session's settled or waiting state and a provider's status. Navigation, Projects, controls and the transcript stay in line.
- Tooltips only name unlabeled controls; never carry critical messages. A tooltip opens on hover and on keyboard focus, not when the app itself moves focus to the control.
- Keys are drawn with `Kbd`; a shortcut next to a tooltip's label goes in `TooltipHint`.
- Approval requests from an agent (run a command, edit a file) are trust decisions: one shared approval component, never restyled per provider.

## UX rules

- UI copy is English.
- Copy must not overclaim. Never imply the app did, decided or observed something without real state behind it. Neutral process language while pending; result verbs only for actual results. No filler ("please", "simply", "just").
- Match in-flight feedback to duration: under 100 ms none; up to 1 s disabled only; 1 to 3 s disabled plus a pending icon or label swap; longer shows stage labels or progress. Reserve space for label and icon swaps.
- Adjacent components in the same flow share icons, shortcut conventions and submit semantics.
- Cancel, Dismiss, Close and Discard are quiet: ghost, no color, no shortcut chip. Esc still works.
- Primary action obvious; default focus on the likely field; Enter submits, Esc backs out.
- Respect reduced motion per element (`motion-reduce:`).
- Missing data shows a direct action to get it. Toasts for transient results; inline persistent errors when the user must read, retry or act.
- Shortcuts: `metaKey` on macOS, `ctrlKey` elsewhere; labels show the binding the platform actually uses. Every binding lives in `lib/shortcuts.ts`; show one with `ShortcutHint`, never a typed label.

### Text interaction

- Keep message prose, inline file references, diagnostic details, code and file contents selectable. Control labels, draggable tabs, disclosure rows, timestamps and line numbers stay out of a passage. A card can contain both controls and readable text. Do not disable selection on the whole card or window.
- A Session drag or panel resize blocks new selections only for its own gesture. Release the guard on drop, cancellation, lost capture, window blur and unmount.
- With a caret or selection in reading content, the platform Select All shortcut acts on the innermost message, code block or rendered file/diff text. It never loads missing history or file rows. Leave text fields, input methods and their native copy, selection and undo shortcuts to the editor.

## Appearance options

Light and dark modes, one Transparency choice for the whole window (Off, 10%, 20%, 30%, 40%, 60% or 80%; D-66), eight color themes in each mode (Neutral, Graphite, Warm, Cool, Midnight, Forest, Ember, Orchid) or the user's own colors, a Contrast amount, the Text settings of [Typography](#typography), and Motion (System, Full or Reduced). The agreed design is in [surfaces](surfaces.md).

- **A theme is three colors.** Accent, background and text, for light and for dark, in `lib/color-themes.json`. `applyColors` puts the chosen theme's or the user's own on the root as `--theme-*`, and `main.css` derives every other tone as a step between them, so washes, cards, the sidebar and the chat follow. The background is the conversation; the chrome stays a step darker (D-59). The accent fills buttons and colors links, focus and the scenes' light. Where it would not reach 3:1 on the background, focus takes the text color and links keep their blue (4.5:1 for a link, which is text); a gray accent keeps them blue too. Contrast (0–100) moves reading text, secondary text and dividers. Status, diff and syntax colors follow the background's own tone: `.dark` means a dark background, `data-mode` the mode it was chosen for. A sidebar with a color of its own derives its tones again under `data-color-area="sidebar"`, which every surface that draws the sidebar carries. Never style a component per theme; a theme that needs a new value gets a token.
- **Transparency is a surface opacity.** The window draws one native material (the system's sidebar material, `NSVisualEffectView`; Liquid Glass was retired in D-66); the root carries `data-window-material` (`min`, `low`, `mediumLow`, `medium`, `high` or `max`) and the page stays unpainted. `AppShell` and `SettingsPage` paint their chrome and panel with `--translucent-sidebar` and `--translucent-conversation` for the chosen level (10%, 20%, 30%, 40%, 60% or 80% chrome transparency, with the conversation kept more opaque for contrast; its layer sits on the chrome's tint, so `--translucent-conversation` is set thinner than the opacity it reaches), mark them `data-translucent`, and the composer turns to glass. Secondary text inside a translucent surface is stronger than on an opaque one. On Windows and Linux each level lets a quarter of its named amount through, or about five eighths where a Linux compositor blurs the desktop (`data-backdrop` is `sharp` or `blurred`), and Settings leaves out 10% and 30%. Settings follows the choice over the blurred app; menus and other dialogs stay opaque.
- **Motion is a root attribute.** Full is the default and keeps animations on with macOS Reduce motion enabled. System follows macOS. Full and Reduced set `data-motion` on the root, which the `motion-safe:` / `motion-reduce:` variants, the recipes and `motionReduced()` honor. Use those variants and the shared function to respect the active choice.
- **Contrast holds in every theme:** 4.5:1 for text, 3:1 for marks and the focus ring, on the opaque surfaces and over a busy desktop. The upper blurred levels on Linux are the exception: a bright window behind a dark one can take text below this.

## Verifying UI work

Inspect the rendered change in light and dark. Use the [pinned reference](ui-implementation-checkpoint.md)
and the running app. Keep reusable and hard-to-reach states in fixtures.
For temporary studies follow [the preview lifecycle](../workflows/ui-composite.md).

- **Writing a fixture.** Put `<name>.fixture.tsx` next to the component. Each named export, wrapped in `defineFixture` from `@/fixtures/define-fixture`, is one state. Name exports after the state they show. The gallery lists them alphabetically, not in source order.
- **Opening the gallery.** Run `pnpm fixtures` in `apps/desktop`. The URL carries the selection (`/fixtures.html?file=components/ui/button&theme=dark`, plus `&palette=warm` for a color theme), so a state can be reopened or captured directly.
- **Checking motion.** The gallery's Motion switch cycles through `system`, `full` and `reduced` (`&motion=full` in the URL). Check an animated composite at both `full` and `reduced`, whatever the machine's own setting. Use the `motion-safe:` and `motion-reduce:` variants, which honor this override, and `motionReduced()` from `@/lib/motion-preference` in code.
- **Checking the system.** `pnpm check:ui` reads every class name under `apps/desktop/src` and rejects what this guide forbids: raw colors and arbitrary values, off-scale and off-rhythm spacing, boxes drawn by hand, raw control heights, hand-built focus rings, bare elements where a primitive exists, hand-spun spinners, extra sizes, radii, shadows, weights and layers. It is part of `pnpm check`. A line that must break a rule says why, on the line or the one above it: `// ui-check-ignore raw-button: the thumbnail itself is the control`. The check reads text; it cannot judge a design.
- **Comparing pictures.** [List affected previews](../workflows/ui-tooling.md#affected-previews) first. `node scripts/ui-capture.mjs --out artifacts/ui-capture/before` captures every fixture state in light and dark. Run it again after the change (`--only <part of a fixture path>` narrows it; `--palettes neutral,warm,cool` adds the color themes) and compare the two folders. These are Chrome pictures of a design against itself. They are not parity evidence for the connected app ([UI parity](../workflows/ui-parity.md)).

## When this guide is silent

1. Follow the closest sibling in `apps/desktop/src/components/`.
2. Check `components/ui/` for a primitive that already encodes the pattern.
3. Check [surfaces](surfaces.md) for the closest approved state.
4. For tokens use `main.css`. Supply both light and dark values for new tokens.
5. Preview a new pattern using existing primitives. Get the owner's decision
   before adopting a new visual direction. For corrections follow [UI parity](../workflows/ui-parity.md).

## Sidebar views

[Projects and Sessions](../specs/projects-and-sessions.md) defines project
groups and Recents. [Activity](../specs/activity-view.md) defines ordering
and attention states. Follow [Shell and sidebar](surfaces.md#shell-and-sidebar)
for the switch, rows and status indicators. Check the existing
[sidebar screen](../../apps/desktop/src/screens/session-sidebar.tsx) before
proposing a change to grouping or navigation.
