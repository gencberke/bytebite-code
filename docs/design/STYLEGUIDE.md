# Sphyrna UI Style Guide

Rules for every UI change. Token values live in `apps/desktop/src/styles/main.css` (canonical); this file documents roles and rules, not values.

The visual language is adapted from Orca (see `orca-reference/` for the upstream documents). We take Orca's look: tokens, type, density, primitives, UX rules. We do not take its screen structure: Orca is organized around worktrees and terminals, Sphyrna around projects, sessions and turns.

## Identity

Monochrome and quiet. Neutral grays carry the chrome; color is reserved for state (focus ring, destructive, agent status, diff). The app frames a conversation and the work an agent does, so its own chrome should recede. When in doubt:

- Reach for `muted` / `accent` / `border` before color.
- Reach for a CSS variable before a hex value.
- Reach for a shadcn primitive before custom CSS.

Two identity exceptions to "color is for state":

- A project's tile uses that project's color from the project palette tokens, and only on the tile.
- A provider's mark uses that provider's brand colors. It is an asset, never a text or surface color, and every provider gets the same treatment.

## Layers

| Layer      | Lives in                                 | Rule                                                                 |
| ---------- | ---------------------------------------- | -------------------------------------------------------------------- |
| Tokens     | `apps/desktop/src/styles/main.css`       | The only place a raw color, font size, radius or shadow is defined   |
| Primitives | `apps/desktop/src/components/ui/`        | shadcn (`new-york-v4`, neutral, CSS variables); no product knowledge |
| Composites | `apps/desktop/src/components/<feature>/` | Product pieces: session list row, message, tool-call card, composer   |
| Screens    | `apps/desktop/src/screens/`              | Layout and data wiring only; no new visual decisions                 |

A lower layer never imports a higher one. A visual decision that a composite needs and no token covers becomes a token first.

## Tokens

- Never hardcode a hex value in component code. A new token goes in `main.css` in both `:root` and `.dark`, is exposed in `@theme inline`, then used.
- Need a tint? `color-mix(in srgb, var(--token) N%, var(--background))` against an existing token, so light and dark stay in step.
- Every change must hold in light and dark.

## Color roles

Tokens pair a surface with a foreground that meets contrast on it; use them together.

| Token                                 | Use for                                                           | Not for                                  |
| ------------------------------------- | ----------------------------------------------------------------- | ---------------------------------------- |
| `background`                          | App canvas                                                        |                                          |
| `card`                                | Panels lifted off the canvas                                      |                                          |
| `popover`                             | Floating menus                                                    |                                          |
| `input`                               | Form field background                                             | Any other surface                        |
| `primary`                             | The single affirmative action in a flow                           | Decoration, hover, secondary actions     |
| `secondary`                           | Lower-emphasis sibling of the primary action                      |                                          |
| `muted`                               | De-emphasized text, captions, placeholders, disabled chrome       | Body copy                                |
| `accent`                              | Hover/active background for ghost buttons and list rows           | Solid filled buttons (use `secondary`)   |
| `destructive`                         | Delete, discard, irreversible actions, error states               | Cancel                                   |
| `border`                              | All hairlines                                                     |                                          |
| `ring`                                | Focus-visible outlines and selection halos                        | Persistent decoration                    |
| `sidebar*`                            | The project/session sidebar only                                   | Any other panel                          |
| `editor-surface`                      | Diff and code viewer panes                                        | App chrome                               |
| `agent-working`, `agent-question`     | Agent run state: working, waiting on the user                     | Generic warning or emphasis              |
| `status-success`, `status-warning`    | Result and needs-attention states                                 | Decoration                               |
| `git-decoration-*`, `diff-*`          | Git status and diff lines                                         | Any other state                          |

List rows: idle transparent, hover `bg-accent`, the persistent current row is `bg-accent` plus `data-current="true"`. Never invent a "selected" color.

The sidebar is the exception. It is a lifted surface (`bg-sidebar`), and its rows use the `sidebar-row-*` tokens:

- Hover: `bg-sidebar-row-hover`.
- Current row (`data-current="true"`): a translucent wash and a faint border, `bg-sidebar-row-current border-sidebar-row-current-border shadow-xs`.

The shared shape lives in `components/session-list/session-surface.tsx`.

Sidebar structure is drawn by two composites in `components/session-list/session-list-groups.tsx`: `SessionSection` (category label and space above; no rule between sections) and `ProjectGroup` (project header; its rows take `underProject` so titles start where the project name starts). Build sidebar lists from them rather than spacing headers by hand.

Sidebar text has three steps:

| Step | Token | Use for |
| --- | --- | --- |
| Primary | `text-sidebar-foreground` | Session titles and project names, at one size and weight. Unread titles are `font-semibold`, not brighter. |
| Secondary | `text-sidebar-secondary-foreground` | Section labels (as category labels), counts, times, state labels, branch, model. |
| Faint | `text-muted-foreground` | Previews only. |

## Chat surface

The session view is the product's main surface and has its own token family (`chat-*`), derived from `background` and `foreground` by mix ratios.

- Primary text on the chat canvas: `text-chat-foreground`; titles and emphasis: `text-chat-foreground-strong`; secondary rows and labels: `text-chat-foreground-faint`. Do not soften `text-foreground` by hand (`text-foreground/85`).
- `text-foreground` and `text-muted-foreground` are for text on a lifted surface inside the chat (cards, menus, composer docks).
- Surfaces: `chat-user-surface` for user messages, `chat-code-surface` for code blocks, `chat-inline-code-surface` for inline code, `chat-composer-surface` for the composer.
- State on the canvas: `text-chat-warning`, `text-chat-diff-added`, `text-chat-diff-removed`, `text-chat-unread`. Never raw palette colors (`text-yellow-500`).
- Transcript row hover is `hover:bg-accent/20`; controls use `hover:bg-accent`.
- Prose column is capped at `--chat-content-max-width`.

Chat type scale, and no other sizes inside the session view:

| Step             | Size | Use for                                                        |
| ---------------- | ---- | -------------------------------------------------------------- |
| `text-sm`        | 14px | Anything read: message prose, activity rows, cards, composer   |
| `text-xs`        | 12px | Labels, timestamps, counters, secondary lines                  |
| `text-2xs`       | 11px | Captions, attribution, uppercase category labels               |
| `text-3xs`       | 10px | Badges and mono pills                                          |
| `text-chat-code` | 12px | Code blocks, diffs, commands, tool output                      |

## Typography

- Sans is Geist. Mono is `var(--font-mono)` for paths, code, commands and anything literal.
- Body letter-spacing is set globally on `body`; do not override per component.
- Outside the chat: 14px body and default buttons, 13px sidebar items and dense rows (`text-row`), 12px sub-text and paths, 11px uppercase meta.
- Use `text-2xs` / `text-3xs`, never `text-[11px]` / `text-[10px]`.
- Category labels: 11px, `font-semibold`, `uppercase`, `tracking-wider`.

## Radius and elevation

- Radii derive from `--radius`. Buttons and inputs `rounded-md`, cards `rounded-xl`, badges `rounded-full`, small marks such as project tiles `rounded-xs`. Do not introduce a new radius.
- Three elevation levels, no fourth: (1) `border` hairline, the default; (2) `shadow-xs` plus a border for outline buttons and embedded cards; (3) `shadow-floating` for popovers and menus.

## Components

- Adding a primitive: run `pnpm dlx shadcn@latest add <name>` in `apps/desktop`, then check the result. The CLI may import `cn` from a package called `cn` and install it: point the import at `@/lib/class-names` and remove the package. Replace `shadow-md` and `shadow-lg` with `shadow-floating`, and any raw color or radius with a token.
- Use a primitive from `components/ui/` before anything custom. Never reimplement headless behavior; extend the wrapper. Keep `data-slot` on roots, merge with `cn()` passing the caller's `className` last, use CVA for variants.
- Buttons: `default` is the single affirmative action; `secondary` sits next to it; `outline` for toolbar and standalone; `ghost` for icon buttons and row triggers; `link` inline in prose; `destructive` never for Cancel.
- Picking a primitive: `Tooltip` (icon label), `HoverCard` (rich preview), `DropdownMenu` (click menu), `ContextMenu` (right-click), `Popover` (click-revealed form or picker), `Dialog` (blocking decision only), `Sheet` (edge panel), `Select` (known list), `Command` in `Popover` (search), `sonner` (transient confirmation), inline text plus `Badge` (persistent status). Do not style one to act like another.
- Icons: `lucide-react` only, `size-4`, default stroke, color inherited. Loading is `<Loader2 className="size-4 animate-spin" />`.
- Tooltips only name unlabeled controls; never carry critical messages.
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

## Verifying UI work

Each composite ships with a fixture (`<name>.fixture.tsx`) that renders it with fixed data in each meaningful state. A UI change is verified by rendering the fixture in light and dark and looking at it, not by reading the diff.

- **Writing a fixture.** Put `<name>.fixture.tsx` next to the component. Each named export, wrapped in `defineFixture` from `@/fixtures/define-fixture`, is one state. Name exports after the state they show. The gallery lists them alphabetically, not in source order.
- **Opening the gallery.** Run `pnpm fixtures` in `apps/desktop`. The URL carries the selection (`/fixtures.html?file=components/ui/button&theme=dark`), so a state can be reopened or captured directly.
- **Checking motion.** The gallery's Motion switch cycles through `system`, `full` and `reduced` (`&motion=full` in the URL). Check an animated composite at both `full` and `reduced`, whatever the machine's own setting. Use the `motion-safe:` and `motion-reduce:` variants, which honor this override, and `motionReduced()` from `@/lib/motion-preference` in code.

## When this guide is silent

1. Follow the closest sibling in `apps/desktop/src/components/`.
2. Check `components/ui/` for a primitive that already encodes the pattern.
3. Check `orca-reference/` for the upstream rule. Its rules and role tables apply; its file paths, lint commands and Orca-only surfaces (worktree sidebar, settings shell, Monaco, plugin themes, SSH latency) do not.
4. If a token question, `main.css` is canonical: use what is there or add a token in both light and dark.
5. Otherwise ask the owner before inventing.

## Planned appearance options

Support light and dark modes, independently selectable sidebar and conversation transparency (including both at once), and several color themes for each mode. Discuss exact palettes and transparency behavior during UI design; implement them through the existing token system.

## Planned sidebar views

- **Project view:** list sessions under their respective projects; projectless sessions follow the project groups without a separate heading.
- **Activity view:** offer ordering by last activity or by attention. Last-activity ordering uses date groups such as Today and Yesterday; working sessions appear separately while running, then return to their date group. Attention ordering uses Needs you, Working and Recent sections, with errors ahead of pending approvals within Needs you; other priority details remain open.

A status bar may include an indicator for Sphyrna’s resource use with a settings button to its left; its exact design remains open. Mark sessions that need attention or have completed work in the sidebar. The owner’s reference card anatomy, state icons and remaining assumptions are documented in `docs/reference/orca-screens.md` under “Sidebar structure (owner’s reference)”; the visual look remains a separate design discussion.
