# UI implementation checkpoint

Pin the approved design revision and covered states here. Follow the [reference rules](../workflows/ui-parity.md#review-screenshots)
for reproducible fixtures and representative images in `docs/images/`. Existing fixture pins remain
valid for their approved states. A provisional preview stays clearly marked.
The issue holds app verification and the owner's actual decision. See
[earlier comparisons](../archive/ui-implementation-checkpoint-before-gen-130.md).
The [parity workflow](../workflows/ui-parity.md) defines the comparison;
[separate tracks](../workflows/journey.md#design-and-engine-on-separate-tracks)
says when a feature may close. Open work is in Linear.

## Scope of December acceptance

On 2026-12-24 the owner accepted the features marked **macOS daily use**
below on 0.3.2-beta.1. This covers the named workflows only. Preserve
unverified interactions and separate platform decisions. The examples
identify what to compare and do not extend approval to every fixture.

**Archive actions ([GEN-334](https://linear.app/gencberke/issue/GEN-334)).**
Archive styling, quick archive and Copy ID were accepted for **macOS daily use**.
The retention decision on GEN-335 is separate.

## Designs of 31 December and 1 January in the native app

Built in the native app: filled state marks (D-104), glass Session details
(D-105), the model picker, its effort current and hidden models (D-106), open
Session details (D-107), Project rows (D-108), and folded edits, Files and the
file reader (D-109). On 2027-01-01 an agent compared pictures of the real views
in dark and light with the approved ones and found no remaining difference in
the parts they show. The owner has not accepted them in the running app, and no
one has looked at them on Windows or Linux. PDF, image and the full folder tree
in Files have no test picture.

## Native 0.5.0 candidate on macOS, 2 January

The integrated Mac driver at `68410bc7` exercised the panel and open files
list. At `ce9967d1` the driver exercised the preview tab and its replacement
(D-113), and verified Session details and line counts
(D-112), file cards and their viewer (D-114), both sidebar views and the
filter submenu (D-115). Real-window captures show the selection on Projects
and Activity. The keyboard check covers Down and focus return separately.
The first twelve cards can request previews. Later cards still open on click.
A hover does not request a preview.

The driver also exercised folded waits, the return from a delegated report
and focus on the empty and filled message field. These are bounded checks.
Full visual comparison, Windows and Linux verification and owner acceptance
remain open. See the [candidate record](../plans/native-rust-desktop.md#macos-050-candidate-2-january).

**App previews** from `ce9967d1` on macOS arm64, dark appearance, 1280 × 850
at 2×. The [driver](../../tests/native-rust/README.md#check-a-local-workflow)
uses synthetic Sessions. Compare the same states on the target desktop and
check focus and interaction separately. The design decisions remain the
acceptance reference.

| App preview | Mac journey | Compare |
| --- | --- | --- |
| [Two running subagents](../images/gpui-mac-folded-agents.png) | `delegate-wait` | Folded work, parent draft, Session details and the Subagents panel |
| [Files below a reply](../images/gpui-mac-file-cards.png) | `generated-files` | Preview row, Show more and focused message field |
| [Activity status filter](../images/gpui-mac-activity-filter.png) | `activity-archive` | Sidebar switch, selected view, grouping and the nested status menu |

## Surface references

**Filled state marks ([D-104](../decisions.md#d-104-state-marks-are-filled)).**
On 2026-12-31 the owner approved filled marks for states alone. This approves
the design; the native app has it. Pin `43e1acaa`, neutral, 2×, in
[dark](../images/filled-states-dark.png) and [light](../images/filled-states-light.png):
today's marks at the left, the approved ones at the right. Use
`session-list/filled-states:comparison` for every Session state, `inApp` for
rows and tabs, and `providerStatus` for Settings.

**Glass Session details ([D-105](../decisions.md#d-105-only-session-details-are-glass-over-the-scene)).**
History: [D-112](../decisions.md#d-112-session-details-stand-on-the-main-frame) replaced this surface on 2027-01-01.
On 2026-12-31 the owner approved a quiet glass for the Session details card
alone. This approves the design; the native app has it. Pin `08f26ef6`,
neutral, 2×, in [dark](../images/details-glass-dark.png) and
[light](../images/details-glass-light.png). Use `session-view/details-glass:approvedCard`
over the strongest scene, `standardScene` for the usual one and `today` to compare.

**Model picker and effort ([D-106](../decisions.md#d-106-the-model-picker-keeps-two-steps-and-draws-effort-as-a-current)).**
On 2026-12-31 the owner approved the two-step picker and the effort current. This
approves the design; the native app has it. Pin `154e74db`, neutral, 2×: the
picker in [dark](../images/model-picker-dark.png) and [light](../images/model-picker-light.png),
the effort at every Codex level in [dark](../images/effort-current-dark.png) and
[light](../images/effort-current-light.png). Use `composer/model-picker-steps` and
`composer/model-picker-parts`. The slider's keyboard focus has no visible ring in
the preview; the app needs one.
On 2027-01-02 the owner asked for the provider filter to stay open. The picker's
pictures show it from pin `a9a5189f`.
On 2027-01-01 the owner approved choosing a provider's shown models. Pin `49a91f81`,
neutral, 2×, in [dark](../images/shown-models-dark.png) and
[light](../images/shown-models-light.png). Use `composer/shown-models-draft:providersPage`,
`openCodeModels`, `onlyShown`, `search`, `hundredsOfModels` and `narrow`.

**Edits in the chat and changes in Files ([D-109](../decisions.md#d-109-edits-fold-in-the-chat-and-files-shows-uncommitted-work)).**
On 2027-01-01 the owner approved both. This approves the design; the native app has it. Pin `49a91f81`, neutral, 2×: Files in [dark](../images/files-reader-dark.png)
and [light](../images/files-reader-light.png), the folded edits in
[dark](../images/edit-run-dark.png) and [light](../images/edit-run-light.png). Use
`files-panel/file-reader-draft` and `session-timeline/edit-run-draft`. The PDF pages
there are drawn samples, not a rendered PDF.

**Side panel tabs ([D-113](../decisions.md#d-113-side-panel-files-open-in-one-preview-tab)).**
On 2027-01-02 the owner approved the preview tab, the tool icons and the list of open
files. This approves the design; the native app has it in source and has not been
compared yet. Pin `bae9b567`, neutral, 2×, in [dark](../images/panel-tabs-dark.png) and
[light](../images/panel-tabs-light.png). Use `side-panel/panel-tabs-draft:comparison`,
`previewSteps`, `openList`, `tabMenu`, `filesCurrent` and `narrowest`.

**Open Session details ([D-107](../decisions.md#d-107-session-details-stay-open-beside-the-conversation)).**
On 2026-12-31 the owner approved the card that stays open. This approves the
design; the native app has it. Pin `154e74db`, neutral, 2×, in
[dark](../images/open-details-dark.png) and [light](../images/open-details-light.png).
Use `session-inspector/open-details:besideBusy`, `besideQuiet` and `narrow`. Take
the surface from D-112.

**Project rows ([D-108](../decisions.md#d-108-project-rows-lose-their-indent-and-folded-projects-say-what-waits)).**
On 2026-12-31 the owner approved rows without an indent. This approves the design;
the native app has it. Pin `154e74db`, neutral, 2×, in
[dark](../images/project-rows-dark.png) and [light](../images/project-rows-light.png):
today at the left, the approved rows at the right. Use
`session-list/project-rows:comparison` and `inApp`.

**Activity filters and cards ([GEN-407](https://linear.app/gencberke/issue/GEN-407)).**
On 2026-12-27 the owner approved the right sidebar in the
[comparison](../images/activity-compact.png) and the [narrow layout](../images/activity-narrow.png).
These are the original isolated compact study on the GEN-400 sidebar with
the Done group from `931fd73c` (280 × 758 dark and 220 × 758 light, neutral,
2×). Use the borderless filter bar, two-line cards, age before state and
harness at bottom right. The previous three-line card is on the left for
comparison. This approval covers the design. See the issue for app evidence.
Later that day the owner replaced the filter bar with the device menu alone and
moved the other filters into Activity settings. The cards are unchanged.
On 2027-01-01 one icon beside search replaced the view buttons, the device menu
and the settings button ([D-115](../decisions.md#d-115-one-icon-beside-search-switches-the-sidebar-view)).
Use `app-shell/sidebar-view-toggle:views` and `menu`.

**Files and continuous previews ([GEN-397](https://linear.app/gencberke/issue/GEN-397)).**
The owner accepted the compact tab strip with tool icons, Files search
and tree, and frameless continuous reading on 2026-12-26 after checking
local resource use. Pin `30466021` at 1280 × 850 in light and dark on macOS.
Use `files-panel/files:tree`, `side-panel/panel-tabs:overflow320` and
`overflow480` for the panel layouts. The Tauri `workspace-files` and
`file-previews` cases cover adjacent pages and expansion. The issue holds
the captures and measured limits. For GPUI use the
[preview tab rules](../specs/workspace-files.md#preview-tab-and-open-files)
and the `panel-workspace-keys` journey.

**Side chat ([GEN-398](https://linear.app/gencberke/issue/GEN-398)).**
On 2026-12-26 the owner approved the side-by-side layout shown in
[`side-chat/side-chat:answered`](../images/side-chat-proposal.png) at
`79f7b5d6` (1280 × 850 capture viewport, 1280 × 800 Session frame,
dark, neutral, reduced motion). The main Turn is running with an unfinished
draft while the side answer offers Add to main draft. Use this revision
for the visual comparison. The other examples illustrate transitions and
edge cases. The connected WebKit run on 2026-12-26 shows the same two
composers, snapshot notice and return action with scripted messages and
the actual Turn controls. See [GEN-374](https://linear.app/gencberke/issue/GEN-374)
for light and dark captures and review of the connected Session details card.

**Claude child usage.** `usage/usage-page:subagentTokens` is provisional for
the cache-write breakdown under Totals in Settings → Usage → Tokens
([GEN-369](https://linear.app/gencberke/issue/GEN-369)).

**Saved approval details.** `session-requests/request-timeline:longApprovalReceipt`
is provisional for the folded and expanded states in `history-resync`.
The existing short receipts and pending cards keep their baseline.

**Import and capture layout review ([GEN-346](https://linear.app/gencberke/issue/GEN-346),
[GEN-345](https://linear.app/gencberke/issue/GEN-345)).**
Use `app-shell/review-directions:compare` to switch between a dialog, a
preview beside the project or above the draft, and a right panel. The
`importDialog`, `importLocal`, `importPanel`, `captureDialog`, `captureLocal`
and `capturePanel` states show each layout without the comparison controls.
These are synthetic proposals. The import entry and continuation policy
were accepted for **macOS daily use**. Window capture left the scope
([D-110](../decisions.md#d-110-window-capture-leaves-the-scope)); its states are
unused.

**Multi-Session workspace (pending).** GEN-329, GEN-366 and GEN-367 use
`session-list/session-preview` (temporaryProjects and activityPreview),
`composer/composer:sessionReference` and `session-tabs/session-panes`
(splitPreview, twoDrafts and twoTools). Compare with native
`multi-session` and `history-selection`. Physical input and visual acceptance
remain open.

**External Sessions ([GEN-79](https://linear.app/gencberke/issue/GEN-79)).**
Reference in `session-list/external-sessions` with
`review`, `partial`, `empty`, `unavailable` and `confirmation`. The connected dialog uses one selection per import.
Import, preview and export were accepted for **macOS daily use**. Use one
client at a time. [GEN-351](https://linear.app/gencberke/issue/GEN-351)
records the approved layout at `44e75964` with Import session below the
composer and project defaults in the model picker. The native
`external-sessions` case also shows the Recents shortcut and interrupted
message action. The layout decision does not verify Windows input.

**Diff comments ([GEN-50](https://linear.app/gencberke/issue/GEN-50)).**
Diff comments and quoted follow-ups were accepted for **macOS daily use**. Compare
`changes-panel/workspace-changes:lineComment` and
`composer/composer:withReviewComment` with `diff-comments`.

**Provider logs ([GEN-81](https://linear.app/gencberke/issue/GEN-81)).**
Logs and the Diagnostics folder action were accepted for **macOS daily use**.
See `settings/application-settings:providerLogs` and `providerLogsFailed`.

**Composer file mentions ([GEN-48](https://linear.app/gencberke/issue/GEN-48)).**
The file list reuses the command and Skill picker. Compare
`composer/composer:fileMentions` to the `workspace-files` captures.
File mentions were accepted for **macOS daily use**.

**Whole-app review of 2026-12-22 ([GEN-348](https://linear.app/gencberke/issue/GEN-348)).**
Shortcut, archive, navigation and approval improvements were accepted for
**macOS daily use**. Turkish physical shortcuts lack independent testing.
The review covered actions in the palette
(`session-search/session-search:actionsOnly`, `actionByName`, `recent`), the
shortcut list (`shortcuts/shortcut-overview`), Undo after an archive
(`session-list/archive-tray:justArchived`) and the greeting that names waiting
Sessions (`new-session/new-session:sessionsWaiting`). Other comparison states include
fixed-width Session tabs with `+` outside the scrolling strip
(`session-tabs/session-tab-strip`), Save beside Cancel while a queued message
is edited (`composer/composer`), no navigator mark for a single Turn, provider
marks and message context in search results, declined calls inside the run
line (`session-timeline/tool-run`), actions under the failed provider in the
update popover (`status-bar/status-bar`), and approval cards that say what is
asked with Decline (`session-requests/approval-card`).

**Session search ([GEN-49](https://linear.app/gencberke/issue/GEN-49)).**
Saved search and Find were accepted for **macOS daily use**. Physical
keyboard input was not separately tested. Compare
`session-search/session-search:savedReply` and `find` with the H1 captures.

**Chat images ([GEN-343](https://linear.app/gencberke/issue/GEN-343)).**
Chat thumbnails and previews were accepted for **macOS daily use**.
Use `attachments/attachments:sentThumbnail`, `sentPreview`, `replyThumbnail`
and `replyPreview` for the comparison.

**App icon ([GEN-339](https://linear.app/gencberke/issue/GEN-339)).**
On 2026-12-17 the owner selected Akıntı 2 (high contrast), replacing the
D-57 icon. The reference is the rightmost icon in the contrast comparison
on GEN-339, source `akinti.png` (SHA-256 prefix `10cf557cb2cc`) at scale 0.712.
`brand/hammerhead-appearances:appearancesInTheDock` shows the compiled
fallback and Icon Composer renders in a simulated Dock. The installed
Dock appearance still needs comparison.

**Turn navigator ([GEN-327](https://linear.app/gencberke/issue/GEN-327)).**
The owner approved `session-view/turn-navigator:interactive` at `abbd669d`
on 2026-12-15. Use the compact hover and selected captures on the issue.
That approval covered the fixture only. Turn navigation was later accepted
for **macOS daily use**.

**Product name ([GEN-325](https://linear.app/gencberke/issue/GEN-325)).**
The idle composer and its demo say “Message ByteBite Code”. Review the
`app-shell/app-shell:settledSession` sample alongside a completed native Turn.

**Settings ([GEN-299](https://linear.app/gencberke/issue/GEN-299)).**
On 2026-12-15 the owner accepted the connected Settings B and Providers
setup at `c9f2e78e` (D-85). Keep the section links, compact choices and
fixed save feedback. Use `settings/settings-directions:groupedGeneral`,
`groupedAppearance`, `groupedSessions`, `groupedTranscript`, `groupedArchive` and
`groupedSaveFailed` at that revision. [D-100](../decisions.md#d-100-settings-uses-one-control-per-kind-and-a-page-per-area)
removes the section links and gives every choice one control. Its drawings in the
same fixtures, with `groupedScene`, `groupedNotifications`, `groupedProviders` and
`groupedSessionsNarrow`, were accepted by the owner on 2027-01-01 at `6aea5a9d`. The setup references are `settings/provider-management:setup`
and `setupNarrow`.

**CLI updates ([GEN-323](https://linear.app/gencberke/issue/GEN-323)).**
On 2026-12-15 the owner accepted the connected Provider updates design at
`c9f2e78e` (D-85), including the persistent shortcut, availability dot,
refresh states and Update all. Use `settings/provider-management:updateAll`,
`status-bar/status-bar:updateAvailable`, `updateIdle`, `updateChecking`,
`updateChecksOff`, `updateCurrent` and `updateCheckUnavailable`.

The app section in `status-bar/status-bar:appUpdateAvailable` is a new proposal
([GEN-338](https://linear.app/gencberke/issue/GEN-338)). The previous approval
covers the provider controls alone.
The What's New dialog and Updates entry in
`status-bar/status-bar:releaseHistory` and `appUpdateAvailable` illustrate
the feature accepted for **macOS daily use** ([GEN-358](https://linear.app/gencberke/issue/GEN-358)).

**Subagents in chat and the side panel ([GEN-319](https://linear.app/gencberke/issue/GEN-319)).**
The owner selected B (one list with inline reports) on December 23. The assembled
panel awaits visual review against that direction. See `session-timeline/child-work`
states `subagentsTabList`, `subagentsTabAllDone` and `subagentsTabReportedResults`.
The model line in `subagentsTabModels`, task names and disclosure cues in
`subagentsTabTasks` and the centered tool group in `side-panel/panel-tabs:newTabTools`
are provisional follow-ups.
The detail header in `delegatedChild` and `splitPanelSettled` is provisional pending owner review.
So is the unfinished task list last, after the Turn, in `severalAfterTurn` (requested 2026-12-22).
The native page follows `delegatedChild`, `splitPanelSettled` and `splitPanelAfterTurn`
in source following the owner's request of 2027-01-02.

The owner approved one-line chat rows, the composer notch and a Turn that folds around its
launches on 2027-01-02 (`session-timeline/subagent-turn`). The original macOS comparison
in the TypeScript desktop used `C9-subagents`, `CS11-subagents`, `delegation` and
`delegation-push` in the dark theme. The Rust desktop needs its own comparison.

**Compact activity ([GEN-316](https://linear.app/gencberke/issue/GEN-316)).**
The owner selected grouped Thinking and tools, task-style rings and an
icon-free working time on December 13. The new references are
`session-timeline/tool-run:compactActivity`, `expandedActivity`,
`runningActivity` and `session-list/session-state-icon:allStates`.
They supersede earlier motion and glyph choices for these states and remain
provisional until the owner accepts the connected views.

**December 13 follow-up (GEN-310, GEN-307).** The earlier pins stand.
The full question prompt and duplicate Project paths await review.
`session-list/archive-tray` and `settings/provider-management:accountsReady`
exercise current components. They do not replace the selected directions.

**Shared baseline (2026-11-20):** start from fixtures merged in `e2ce4c6`,
with later pins for affected states. This is the redesign the
owner approved in [D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)
([style guide](STYLEGUIDE.md), [surfaces](surfaces.md)). The owner accepted the native fixture/app pairs and
their listed differences on 2026-11-20, which pins this revision as the
approved baseline ([GEN-130](https://linear.app/gencberke/issue/GEN-130), with
the GEN-30 checklist). Compare later changes under [D-96](../decisions.md#d-96-preview-new-designs-and-reserve-review-for-owner-decisions). Existing accepted states retain their baseline.

## Earlier reference pins

Use the relevant pin for unchanged states. Later decisions and the current
surface take precedence. The records include dated follow-ups and comparisons.
Local artifact paths are historical leads only.

- [Delivery and conversation](../archive/design-pins-2026-12-13.md#delivery-and-conversation)
- [Sidebar and archive](../archive/design-pins-2026-12-13.md#sidebar-and-archive)
- [Changes, queue and composer](../archive/design-pins-2026-12-13.md#changes-queue-and-composer)
- [Providers and workspaces](../archive/design-pins-2026-12-13.md#providers-and-workspaces)
- [Fork, compaction and resources](../archive/design-pins-2026-12-13.md#fork-compaction-and-resources)
- [Delegated work](../archive/design-pins-2026-12-13.md#delegated-work)
- [Window and first-run history](../archive/design-pins-2026-12-13.md#window-and-first-run-history)
- [M1 connections](../archive/design-pins-2026-12-13.md#m1-connections)

## First run and provider setup

**First run beside the ocean (GEN-355), accepted by the owner on 2026-12-22 at `baf6cffe`:**
every `onboarding/onboarding` state. They replace the first-run pictures this
[earlier record](../archive/design-pins-2026-12-13.md#window-and-first-run-history) identifies, with their centered layout and Open Settings button.
`agentsSmallWindow`, `agentsTrouble`, `withoutOcean` and `withoutOceanNarrow` are new.

**Provider dead ends and Settings tidy (GEN-245), accepted by the owner on 2026-12-05:**
`session-timeline/plans-and-notices:providerStatus` (new),
`new-session/launch-connection:missingCli` and `signedOut` (Open Settings),
`onboarding/onboarding:agentsNoneReady` (Open Settings) and `basicsSaveFailed`
(new), `settings/provider-management:signInRefused` (new) and every
`settings/provider-management` state (no Providers heading),
`settings/settings:appearance` (no Appearance or Transparency heading) and
`settings/application-settings:general` (permission line, Full access caution,
Preferred editor). Retired: `settings/settings:general`, `providers` and
`providersChecking`, and `new-session/provider-setup`.

Launch provider checks and setup failures still use `new-session/launch-connection`.
The old Connection details states retired under
[GEN-140](https://linear.app/gencberke/issue/GEN-140).

## Extensions

The owner selected the standalone page on 2026-12-26
([GEN-386](https://linear.app/gencberke/issue/GEN-386)). The baseline is
`ce1ab270`, `components/extensions/extensions` at 1320 × 864, dark and light,
`discover`, `installed`, `configuration`, `install`, `updates` and `reviewUpdate`.
Use `narrow` at 556 × 864. The owner's [filter and grouping changes](surfaces.md#extensions)
supersede the mixed lists and old filter placement. Use `bab85b76` for those
changes. Check combined, filtered and narrow Installed separately. The native
`extensions` case captures the [connected scope](../specs/extensions.md#connected-scope)
in WebKit, including the return from a slash miss. The example capabilities and slash menu
are not evidence of native support. App parity and owner acceptance of
the implementation remain open.

## Visual replies

The [GEN-357](https://linear.app/gencberke/issue/GEN-357) comparison uses
`session-timeline/chat-markdown` states `visualReply` and `technicalReply`
in the native `visual-replies` case. These illustrate the desktop width. Completed visual replies were accepted
at `35db9e27` on 2026-12-22. The [surface](surfaces.md#conversation-and-requests)
describes the affected states. Previous chat acceptance did not cover them.
The linked page card (`linkedPage` at `e4d24691`, native case `html-page`) is
provisional for [GEN-363](https://linear.app/gencberke/issue/GEN-363) and
[Windows](https://linear.app/gencberke/issue/GEN-371). The fixture's blank
frame compares the card chrome. The test app runs an interactive page.
Use the visual replies case for keyboard and resting table controls.
