# UI implementation checkpoint

Pin the approved design revision and covered states here. For new approvals,
link a [sanitized reference](../workflows/ui-parity.md#review-screenshots)
in `docs/images/` and name any reusable fixture. Existing fixture pins remain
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

## Surface references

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
were accepted for **macOS daily use**. Capture consent and layout remain
separate decisions on GEN-345.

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

**Window capture ([GEN-83](https://linear.app/gencberke/issue/GEN-83)).**
Reference in `attachments/window-capture` with `review`,
`inspectText`, `textTruncated`, `textUnavailable`, `windowUnavailable`, `sessionChanged`,
`inDraft` and `inDraftWithText`. No connected capture or approved parity.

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
`groupedSaveFailed`. The setup references are `settings/provider-management:setup`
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
The two-line chat rows in `narrowColumn` and `severalChildren`, and the detail header in
`delegatedChild` and `splitPanelSettled`, are provisional pending owner review.
So is `severalAfterTurn`: running children in one folded group and the
unfinished task list last, after the Turn (requested 2026-12-22).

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
with later pins below for affected states. This is the redesign the
owner approved in [D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)
([Capy appearance study](capy-appearance-study.md), [style guide](STYLEGUIDE.md),
[surfaces](surfaces.md)). The owner accepted the native fixture/app pairs and
their listed differences on 2026-11-20, which pins this revision as the
approved baseline ([GEN-130](https://linear.app/gencberke/issue/GEN-130), with
the GEN-30 checklist). Compare later changes under [D-96](../decisions.md#d-96-preview-new-designs-and-reserve-review-for-owner-decisions). Existing accepted states retain their baseline.

**December 13 decisions.** [GEN-310](https://linear.app/gencberke/issue/GEN-310)
pins `app-shell/design-comparison:compare` at `fb2f63b9`. Compose A's body
with B's question, approval and queue tray. Working follows the latest message,
Completed lives inside Worked for. Use Summary A, fixed Archived without an
outer box, New tab B with A tabs and Changes A, and Usage C with bars in both
states. Settings B superseded A on December 15. [GEN-304](https://linear.app/gencberke/issue/GEN-304)
uses the top-row activity time at `e65abea7`. The sender state
`session-timeline/user-message:agentMessage` is pending
[GEN-301](https://linear.app/gencberke/issue/GEN-301) review. These choices
do not establish parity or acceptance of the integrated app.

**Live conversation (2026-12-12).** These additional data states use existing
components and await owner review. The queue and guidance keep their drawings.

- `session-timeline/tool-run:hostedToolDetails` and `hostedShell` show an open
  search and shell command (653188b3, 698fa362,
  [GEN-311](https://linear.app/gencberke/issue/GEN-311)).
- `session-timeline/child-work:splitPanelLoading` keeps Back available while
  both list and detail are loading (052dea7c,
  [GEN-312](https://linear.app/gencberke/issue/GEN-312)).
- `session-timeline/history-content:loadingReplacement` keeps the visible
  answer above its pending state (fc4bff3f,
  [GEN-226](https://linear.app/gencberke/issue/GEN-226)).
- `status-bar/status-bar:beforeRefill` and `afterRefill` show one usage
  window crossing its reset (379061a6,
  [GEN-229](https://linear.app/gencberke/issue/GEN-229)).

**Consolidation before M2 (2026-11-24).** [GEN-250](https://linear.app/gencberke/issue/GEN-250)
pins the drawings at `7c427ac` for the Turn line, changed-files line, canvas
tables, background work, Session popover, side-panel tabs, Files tree and file
viewer. The [surfaces](surfaces.md#planned-surfaces-and-choices) name the fixture
families. Follow the results for [timeline](https://linear.app/gencberke/issue/GEN-249),
[changed files](https://linear.app/gencberke/issue/GEN-251),
[background tasks](https://linear.app/gencberke/issue/GEN-71),
[inspector](https://linear.app/gencberke/issue/GEN-255) and
[Files and links](https://linear.app/gencberke/issue/GEN-253).
The 2026-11-25 design pass changed tool disclosure, inspector spacing and
file viewer highlighting. The linked issues identify the revisions compared.

**Working conversation and steering (2026-11-27).** The working Turn uses its
live content. Stopping retains explicit feedback. Steering delivery uses
`session-timeline/user-message:steerDelivery` and the composer keeps the
separate main-agent task tray. The changed fixtures in `9a55f174` are the
reference for the chat flow accepted on [GEN-282](https://linear.app/gencberke/issue/GEN-282).
The working revision for the sidebar harness mark and default model picker
pane is `17d94e34` ([GEN-280](https://linear.app/gencberke/issue/GEN-280)).

**Activity view (2026-11-29).** The connected sidebar compares with
`session-list/sidebar-views:projectView`, `activityByAttention` and
`activityByLastActivity` from the shared baseline. The states those
compositions did not show were first drawn at `bb546c12`
for [GEN-77](https://linear.app/gencberke/issue/GEN-77):
`session-list/activity-view:projectlessCards`, `olderDateGroups` and `empty`,
and `settings/application-settings:sidebarRows` and `sidebarSaveFailed`.
For the November 30 revision use `8ed59279` for those states and the rows in
`session-list/session-archive`. It introduced one-line Projects rows, a
worktree beside the Project, fading titles and ordering from the view
toggle's context menu. The owner accepted Activity, the sidebar revisions
and their defaults on December 5 (GEN-77).
[GEN-290](https://linear.app/gencberke/issue/GEN-290) supersedes the
November age rule with icon-only states. The later
[settled-card time choice](https://linear.app/gencberke/issue/GEN-304)
is a separate change. The `m2-parity` captures for
that content are local, in `artifacts/native/2026-11-30T13-47-16.556Z`;
`olderDateGroups` has a fixture capture only.

**Session archive (2026-11-29).** The connected Session menu, Settings →
General archive groups and archived reading state used the composites
at `bb546c12`. The owner accepted the wired work on 2026-12-05 under
[GEN-45](https://linear.app/gencberke/issue/GEN-45):
`session-list/session-archive:menuWithArchive`, `archiveRefused` and
`restoreBeforeSending`, and `settings/session-archive-settings:archiveOff`,
`archiveOn`, `archiveDaysInvalid` (later replaced by `deletionOnly` when GEN-335 switched to preset timers), `archiveSaveFailed`, `listLoading`,
`listEmpty`, `listReadFailed`, `listMore` and `restoreStates`.

**Notifications (2026-12-06).** The connected Notifications page keeps the
approved `settings/settings:notifications`. The owner accepted the wired permission
states on 2026-12-06. The fixture set at `f50f9e6d` includes unselected
alternatives. See [GEN-41](https://linear.app/gencberke/issue/GEN-41):
`settings/notification-settings:askingPermission`, `permissionDenied`,
`permissionWithdrawn` and `unavailable` (built), with the alternatives
`askingPermissionSwitchOn`, `askingPermissionSpinner`, `permissionDeniedNote`,
`permissionDeniedNotice`, `unavailableDisabled` and
`unavailableGroupDescription`.

**Right panel clarity (2026-12-05).** The Changes list groups its files under
one heading per Git layer instead of a layer label on every row, in
`changes-panel/workspace-changes:currentChanges` and `trackedTypeChange`
(GEN-296). The file viewer's Open in editor now reports in the side panel,
above the file, with the existing `EditorAttemptNotice` card instead of beside
the composer, and a file read before and now missing says it is no longer in
the workspace with Retry (`files-panel/files:fileNoLongerInWorkspace`); the
panel's editor card reuses the composer's and has no fixture of its own. These depart
from the accepted baseline; the owner accepted them on 2026-12-05
([GEN-296](https://linear.app/gencberke/issue/GEN-296)).

**Queue tray (2026-12-05).** The queue above the composer, its edit state and
the reasons a queued row cannot steer compare with composites the owner
accepted on 2026-12-05
in [GEN-294](https://linear.app/gencberke/issue/GEN-294) (with
[GEN-292](https://linear.app/gencberke/issue/GEN-292) and
[GEN-293](https://linear.app/gencberke/issue/GEN-293)):
`composer/work-control:queueOne`, `queueThree`, `queueMany`, `queueCollapsed`,
`queueEditing`, `queueInsteadOfSteer`, `queueSteerNotReady`, `queueThumbnails`,
`resuming` and `resumeTriedAgain`; the existing `paused`, `queuedAttachment` and
`composer/held-queued-messages:heldMessage` now draw in the same tray.
`queueInsteadOfSteer` gives a Turn in Plan as its reason since 2026-12-14,
when Claude Code began to steer (D-83); only its words changed.

**Sidebar Show more (2026-12-05).** A Project or Recents that lists only its
newest five Sessions, the ones waiting past them, and its Show more and Show
less rows compare with composites the owner accepted on 2026-12-05,
in [GEN-290](https://linear.app/gencberke/issue/GEN-290):
`session-list/sidebar-views:projectShowMore` and `projectShowLess`.

**Queue paused (2026-12-05).** A Session whose held queue waits for Resume
shows Queue paused on its row, card and tab. It compares with composites at `28f09ffe`, accepted by the owner on 2026-12-05 in
[GEN-245](https://linear.app/gencberke/issue/GEN-245):
`session-list/session-card:queuePaused` and the held-queue row in
`session-list/session-row:readUnreadAndStates`.

**Card composer and New session headline (2026-12-05).** The app's composer
and New session compare with the GEN-290 composites in place of the D-57 pill
pins below: `new-session/new-session:gitProjectReady` for the launch canvas
and `composer/composer:workingCodex` for the working composer (named
`headlineGitProject` and `composer/card-composer:working` until GEN-307). The task tray on
the card and the latest Turn's context in the Session details compare with
`session-timeline/reported-progress` at `1a6e6713`. The owner accepted these
native pairs on 2026-12-05 ([GEN-290](https://linear.app/gencberke/issue/GEN-290)).

**Fixtures on today's design (2026-12-07).** Under
[D-75](../decisions.md#d-75-fixtures-show-todays-design) every fixture that
shows the composer, New session, the side panel, the status bar or the Session
details shows today's design, and the superseded fixtures are retired. A pin
below that names a retired fixture still holds at its commit. For the moved
states and comparison against the current gallery, see
[GEN-307](https://linear.app/gencberke/issue/GEN-307).

**OpenCode provider rows (2026-12-07).** OpenCode, with its own mark (owner,
2026-12-06), is a fourth provider row with no approved reference, waiting for
the owner on [GEN-302](https://linear.app/gencberke/issue/GEN-302) at
`90cbbc06`: its row in `settings/provider-management:ready`, `checking`,
`stale` and `updateChecks`, in `onboarding/onboarding:agentsCheckingFirst`,
`agentsAllReady`, `agentsOneMissing`, `agentsNoneReady` and
`agentsNeedsUpdate`, and in the harness strip of
`new-session/new-session:providerPickerOpen`; and the pending states
`settings/provider-management:openCodeMissing` and `openCodeOldVersion`,
`onboarding/onboarding:agentsOpenCodeOldVersion` and
`new-session/new-session:providerPickerOpenCode`. The first run labels an
older OpenCode "Ready" with a warning where Settings says "Unsupported
version"; the owner decides whether that stays.
Since `3d749bb3` (2026-12-07, D-76) every state above shows a dimmed mark
(one colour, lower fill opacity), and two pending states show OpenCode's one
mode: `composer/work-modes:openCodeModeMenu`, its menu describing Full access
without a choice, and `openCodeIdle`, with no Plan control. Before/after
pictures in light and dark are in
`artifacts/night-shift/design/gen-302-mark/` (local). Native pairs from
`--ui-parity --case opencode` (2026-12-07) compare `openCodeIdle`,
`openCodeModeMenu`, `providerPickerOpenCode` and the OpenCode row of
`ready` with the real app: the mode menu matches; the app shows no effort
until a Session reports one, lists only the registered providers and
models, and its Providers page reads "Add account" where the fixture says
"Add instance". Pictures: `artifacts/night-shift/design/native-2026-12-07/`
(local).

**Usage limit (2026-12-06).** A Turn the provider stopped at a usage limit
shows one faint line with inline actions in place of its failure notice, the
Session row and card show the Usage glyph in the warning tone, and Settings →
General adds "Resume after usage limits". In the fixture review of 2026-12-06
the owner chose the line (variant C) over the warning notice and the composer
tray, and approved the icon variants; variant 1 is wired
([GEN-72](https://linear.app/gencberke/issue/GEN-72)). The app compares with
`session-timeline/limit-notice:notice`, variant 1 of
`session-list/session-state-icon:limitedVariants`, and
`settings/application-settings:resumeAfterLimits`. No independent design
review has run yet.

**Slash menu and Skills (2026-12-06).** The composer's `/` menu, Skill pills,
queued and steered messages with Skills and a sent message's Skills have no
approved reference. They compare with pending composites at `1cdd35b1`, as
recorded on [GEN-75](https://linear.app/gencberke/issue/GEN-75):
`composer/composer:providerMenuOpen`, `providerMenuSkillHint`,
`providerMenuSkillsInText`, `providerMenuNoMatch`, `providerMenuLoading`,
`providerMenuFailed`, `providerMenuUnavailable`, `providerMenuEmpty`,
`providerCommandInserted` and `providerSkillPills`;
`composer/work-control:queueSkills` and `queueEditingSkills`; and
`session-timeline/user-message:sentWithSkills`, the owner's choice B of
2026-12-06. The row, section and state alternatives (`providerMenuRowB` to
`providerMenuStatesC`) are alternatives, not additional accepted states. An independent design review ran on
the menu before this revision.

**Session worktrees (2026-12-06).** The workspace menu in the New session
headline, the worktree row in Session details, "Creating worktree" on the
first Turn and the removal choice in the delete dialog were accepted
visually on 2026-12-06 under [GEN-74](https://linear.app/gencberke/issue/GEN-74), using the existing
picker, row, Turn line and dialog recipes. Wired:
`new-session/new-session:workspaceMenuA` and its open states,
`session-inspector/session-inspector:worktreeInline`,
`worktreeUnavailable`, `worktreeCreating` and `worktreeNotCreated`, `session-timeline/session-turn:creatingWorktree` and
`worktreeNotCreated`, and `session-list/session-menu:deleteWorktreeA`,
`deleteWorktreeARemove`, `deleteWorktreeAClean`, `deleteWorktreeShared`,
`deleteWorktreeMissing`, `deleteWorktreeLocked` and `deleteWorktreeLoading`.
For comparison only: `workspaceMenuB*`, `workspaceMenuC*`, `worktreeTwoLines`,
`deleteWorktreeB` and `deleteWorktreeC`. No independent design review has
looked at them yet.

**Session fork (2026-12-08).** The owner selected A in the December 8
[GEN-67 record](https://linear.app/gencberke/issue/GEN-67) for
`session-timeline/session-fork:replyActionA`, `markerA`, `inheritedUnsentA`
and `inheritedBoundA` (fixture pin `9316f748`). On December 22 the owner
deferred the return transfer, retaining `session-view/bring-back:windowBarA`,
`composer/fork-transfer:stagedPillA` and `carriedLineB`. The design choices
do not establish acceptance of the connected app.

**Compaction (2026-12-08).** The owner chose variant A of the compaction
notice and no Compact/Keep choice on the composer (D-78); `noticeB` and
`composer/compact-choice` are removed. The pending composites, for the
owner's look on [GEN-73](https://linear.app/gencberke/issue/GEN-73), are
`session-timeline/compaction-notice:noticeA` (Stop only in the composer) and
`noticeNarrow`, drawn by `CompactionNotice`, and
`settings/compaction-setting:compactIdleSessions` and
`compactIdleSessionsNever`, drawn by `CompactIdleSessionsRow`
(`compactIdleSessionsBeforeExpiry` was removed on 2026-12-08 with the
option until slice 5 is built; its neighbour rows show the General page's
current rows). The app wires both: the timeline maps every
compaction Item onto the notice and Settings → Sessions shows the row. While a
compaction runs, a queued message waits in the existing queue tray with no
Steer (Send now was removed on the owner's decision of 2026-12-08). Pictures of the
wired states beside the fixtures, light and dark:
`artifacts/night-shift/design/step7-compaction/`.

**Resource usage and Keep awake states (2026-12-07).** The resource
popover's first sample, shared runtime, partial, failed and uncounted-window
states and Keep awake's refused assertion have no approved reference; the
measured and idle popover and the On/Agent/Off menu keep theirs. They are
composites at `abe10e5b`, recorded on
[GEN-44](https://linear.app/gencberke/issue/GEN-44), in
`status-bar/resource-keep-awake-states`. The owner chose variant A of
both on 2026-12-08, and B and C are removed: the selected revision is
`resourcesFirstSampleA`, `resourcesSharedRuntimeA`, `resourcesPartialA`,
`resourcesReadFailedA`, `resourcesWindowExcludedA`, `keepAwakeFailedA` and
`keepAwakeFailedAOpen`, drawn by `ResourceUsageIndicator` and
`KeepAwakeMenu`. The app's bar wires both readouts to them. See GEN-44 for the result.

**Design review of the fork, compaction and resource variants
(2026-12-07).** An independent design review (Claude Opus 5.5,
design-reviewer) read the three entries above, and its fixes are in the pins
given there: delivery-neutral and wrapping carried lines; a true source-side
marker line; inherited replies keep their time; Bring back labelled by its
verb with its source in its name and tooltip, focus kept while busy, a
non-Return glyph, Merge back drawn, the menu's unseeable busy state removed;
the staged pill names itself and refuses through the composer's own line;
no collapse-all glyph on the notice or the chip, one working sign, the chip's
label kept when narrow and in its own slot, keyboard tooltips on line B; the
compaction setting drawn; resource C added, the first sample's header and
note reworded, B's retried failure no longer red and no empty CPU cell;
Keep awake says "computer", marks a refusal by shape, not color alone,
describes its menu by the reason and keeps B's tint readable and open.
The December 8 decisions above supersede the conflicting recommendations
for Compact/Keep and the resource popover.

**Delegated work in the parent chat (2026-12-12).** The owner accepted
the grouped child rows, approval notice, reports and results in the
December 9 reinstall (`c4ff0122`, [GEN-69](https://linear.app/gencberke/issue/GEN-69)).
Use that revision for the installed presentation. The earlier pairs below
predate the grouping change. For the two accepted Archive refusal messages
(scheduled resume and provider subagent), see
[GEN-309](https://linear.app/gencberke/issue/GEN-309). The delegated archive
dialog has its own comparison below.

**A delegated child in its parent's chat (2026-12-07).** GEN-69 slice 7
wires the child-work composite (GEN-68 and GEN-308)
for a delegated child: it compares with `session-timeline/child-work:delegatedChild`
for the line and its detail, `waitingForApproval` for the child's approval
in the parent's dock, and the end lines of `allStates` for the line that
opens a delivery Turn, which may stack one per delivered task. Native
pairs from `--ui-parity --case delegation` (2026-12-07) compare
`waitingForApproval`, `delegatedChild` and `deliveryStackedA` with the real
app: the child's approval sits in the dock above the composer, and the
detail's usage line names the model as the call named it ("haiku · Low").

**The child's line, its usage and several deliveries (2026-12-07).** The
owner's answers of 2026-12-07 revise the child-work composite at
`f452fb95`. The delegated
samples (`delegatedChild`, `narrowColumn`) drop the kind `Task` and show
the title alone, the detail's usage line reads "claude-opus-5-5 · High",
and an end line keeps how its child ended in sight beside a long title.
One Turn delivering three tasks (one failed, one with a long title) is
`deliveryStackedA`: the end lines stacked as the app draws them, 12px
apart in the Turn's gap. The owner chose it on 2026-12-08 ("stacked looks
clean"); the grouped variant B is removed. The parent's sidebar row with
only a delegated task running uses the approved background-task mark of
`session-list/background-session:amongStates`. The owner replaced that mark
with Working on 2026-12-22 (GEN-319).

**The Request notice's Turn (2026-12-08).** The Turn a delegated child's
Request notice starts opens with the child's line, not a user's message:
`session-timeline/child-work:requestNotice` shows it with an end line's
recipe saying "asked for approval" without a state on the mark, and the
plain line left when the child is no longer listed. Pictures are in
`artifacts/night-shift/design/gen-69-request-notice/`.

**What the parent's agent received from its child (2026-12-08).** The
lines a delegated child's report and pushed result leave in its parent's
working Turn use
`session-timeline/child-work:eventLinesReceivedC` at `aa4ad297`, the
owner's choice C of 2026-12-08. Native pairs
from `--ui-parity --case delegation-push` (2026-12-08) compare it with the
real app after the report, after the pushed result, and with the settled
Turn folded and opened: the anatomy, order, marks, type and tones match in
light and dark. The scripted peers run no tools and report no progress or
usage, so the app's Turn shows the child's lines alone.

**Archive with delegated tasks running (2026-12-07).** The choice D-77
offers when Archive meets running delegated tasks (archive when they end,
stop and archive, or cancel), the waiting archive and its end have no
approved reference. The owner chose variant A on 2026-12-07; variant B
(the Session menu's submenu and the composer tray) was removed. A's states
in `session-list/delegated-archive` include the dialog (`dialogOneTaskA`, `dialogSeveralTasksA`,
`dialogRefusedA`, and `dialogWaitingA` for Archive again while an archive
waits) and the line after the Turn it was asked at (`waitingA`,
`notArchivedA`). They are wired on GEN-69; native pairs from
`--ui-parity --case delegation-archive` (2026-12-07) compare
`dialogOneTaskA` and `waitingA` with the real app, which match in anatomy
and copy. See [GEN-70](https://linear.app/gencberke/issue/GEN-70) for the
separate `notArchivedA` comparison.

**Window close confirmation (2026-11-29).** Closing the last window with the
close preference off and work still running asks in the window
(`app-shell/close-window-dialog:confirmation`), built from the dialog recipe.
The owner accepted the dialog, closing and reopening on December 5
under [GEN-76](https://linear.app/gencberke/issue/GEN-76).

**Composer, New session and app identity (2026-11-21).** [D-57](../decisions.md#d-57-adopt-the-pill-composer-new-session-canvas-and-solid-app-icon)
pins `17ba7c8` for the pill composer (`composer/pill-composer:session`),
the launch canvas (`new-session/pill-new-session:gitProjectReady` and
`folderWithoutGit`) and the Solid app icon
(`brand/hammerhead-appearances:appearancesInTheDock`). The reference panels use
sample data. The live provider, Project and workspace determine which options
appear. The 960×640 launch canvas and working composer were compared in light
and dark. The original Solid icon was compared with the Apple and Finder renders. The native result is on [GEN-188](https://linear.app/gencberke/issue/GEN-188).

**Readable type and frameless composer controls (2026-11-22).** [D-59](../decisions.md#d-59-readable-type-and-one-appearance-system-after-codex-desktop)
revises the composer fixtures in place: `composer/pill-composer` and
`composer/composer` show the 46px bar and frameless controls, and every fixture
uses the system face at the 14px interface size. See [GEN-197](https://linear.app/gencberke/issue/GEN-197) and
[GEN-198](https://linear.app/gencberke/issue/GEN-198) for the results.

**Composer draft type and attachment thumbnails (2026-11-29).** The owner
approved the lower example on [GEN-281](https://linear.app/gencberke/issue/GEN-281):
the draft at the reading size on a 1.4 line, attachments on the text's leading
edge and thumbnails of ready images. `7c03320e` revises `composer/composer` and
`composer/pill-composer` in place and adds `composer/composer:imageDraftThumbnails`,
`mixedFileAndImageDraft`, `thumbnailFailed`, `imageDraftSmallestText`,
`imageDraftLargestText`, `singleLineSmallestText`, `singleLineLargestText` and
`new-session/new-session:imageDraftThumbnails`. The fixtures use sample
pictures. They are the working reference until the owner accepts the native
pairs on the issue.

**Harness rail in the model picker (2026-11-22).** The owner chose option B of
the three drafts on [GEN-192](https://linear.app/gencberke/issue/GEN-192). The
New session fixtures (`new-session/pill-new-session`, `new-session/new-session`,
whose `providerPickerOpen` state now opens the model picker on its rail) drop the
harness chip. The session composer fixtures show the rail with only their own
mark. The drafts' fixture `composer/harness-model-picker` is retired. See [GEN-192](https://linear.app/gencberke/issue/GEN-192) for the result.

**First run beside the ocean (GEN-355), accepted by the owner on 2026-12-22 at `baf6cffe`:**
every `onboarding/onboarding` state. They replace the first-run pictures this
page pins elsewhere, with their centered layout and Open Settings button.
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

**States built with the M1 connections:** `new-session/new-session:managedPickerOpen`
and `session-list/workspace-session:managed` ([GEN-18](https://linear.app/gencberke/issue/GEN-18);
its `launch-connection:managedDetailsOpen` retired with Connection details);
`session-requests/approval-card:mcpConnector` ([GEN-131](https://linear.app/gencberke/issue/GEN-131));
`session-requests/approval-card:claudeMcpConnector` is provisional ([GEN-138](https://linear.app/gencberke/issue/GEN-138));
`session-timeline/plans-and-notices:providerProcessFailure` ([GEN-133](https://linear.app/gencberke/issue/GEN-133));
`session-timeline/tool-run:externalToolsRunning` and `externalToolsSettled`
([GEN-134](https://linear.app/gencberke/issue/GEN-134)); steering delivery as
`session-timeline/user-message:steerDelivery`, which replaced the composer's
`composer/work-control:applied`, `rejected` and `uncertain` receipts on 2026-11-27
([GEN-19](https://linear.app/gencberke/issue/GEN-19)). Whether each is
accepted is on its issue.

The provider update whose installed version could not be verified uses
`status-bar/status-bar:versionUnverified` for owner review
([GEN-146](https://linear.app/gencberke/issue/GEN-146)).

**GEN-130 comparison (2026-11-20):** `e3ae7b6` identifies the assembled app
compared against the `e2ce4c6` redesign. The pairs and accepted differences are
on [GEN-130](https://linear.app/gencberke/issue/GEN-130). The provider update and
version states use `status-bar/status-bar`, `settings/provider-management` and
`composer/composer` ([GEN-137](https://linear.app/gencberke/issue/GEN-137)).
D-55's references include the tab actions menu
(`session-tabs/session-tab-strip:tabActionsMenuOpen`), signed-out setup
(`new-session/launch-connection:signedOut`) and idle Codex composer
(`composer/work-modes:codexIdle`). The landing fixture is retired.

## Dashboard

The owner approved two chat-first layouts from interactive drafts on
2026-12-23 ([GEN-356](https://linear.app/gencberke/issue/GEN-356),
[D-94](../decisions.md#d-94-use-two-chat-first-dashboard-layouts)). The
connected composite is `dashboard/dashboard`. Its states cover
[Overview](../images/dashboard-overview.png), a conversation, a
[recap in the conversation](../images/dashboard-recap.png) with Usage folded,
a pending answer, [Reading & chat](../images/dashboard-reading.png), an empty
week and both narrow layouts. The images show the fixtures with sample data.
The earlier drafts are retired. The December 24 revision of these states
with Recent work, Project activity, a resizable column, separate scroll
areas and searchable Sessions is provisional. The linked images preserve
the December 23 layouts.

Compare the overview, conversation, recap and reader in the native `dashboard`
case, with the Sessions list, folded and full Usage, Settings and the narrow
window. Compare brand marks and the stacked cost and token shares in both
themes. The model selector names the available account and model. The Session
link names its real target. Scheduled recaps and direct delivery follow D-90.
Acceptance in the app remains with the owner.
Use the visual replies case for keyboard and resting table controls.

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
