# UI implementation checkpoint

This page records, per surface and state, the fixture revision the real app is
compared with and where that stands: not compared, compared, or accepted by the
owner. From 2026-11-20 (D-49) the account of a comparison (captures, checks,
what was seen) goes in the Linear issue's result, not here; earlier comparisons are in the [archive](../archive/ui-implementation-checkpoint-before-gen-130.md).
The [parity workflow](../workflows/ui-parity.md) defines the comparison;
[separate tracks](../workflows/journey.md#design-and-engine-on-separate-tracks)
says when a feature may close. Open work is in Linear.

**Current working revision (2026-11-20):** every surface of the real app is
compared with the fixtures as merged into `main` in `e2ce4c6`: the redesign the
owner approved in [D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)
([Capy appearance study](capy-appearance-study.md), [style guide](STYLEGUIDE.md),
[surfaces](surfaces.md)). The owner accepted the native fixture/app pairs and
their listed differences on 2026-11-20, which pins this revision as the
approved baseline ([GEN-130](https://linear.app/gencberke/issue/GEN-130), with
the GEN-30 checklist). A later visible change is compared with it and needs its
own acceptance. Existing accepted states retain their baseline.

**Consolidation before M2 (2026-11-24).** The owner accepted the drawings of
[GEN-250](https://linear.app/gencberke/issue/GEN-250) for now at `7c427ac`, after
one revision and an independent review whose broken states were fixed: the
Turn line and changed-files line, canvas tables, background task rows and end
lines, the held queued message, the sidebar's background state, the Session
popover, the right panel's open-item tabs, the Files tree and file viewer, and
the file-link setting ([surfaces](surfaces.md#planned-surfaces-and-choices)).
The Turn line, canvas tables and the comma run sentence are built
([GEN-249](https://linear.app/gencberke/issue/GEN-249)): their states now live in
the approved `session-timeline/session-turn`, `chat-markdown` and `tool-run`
fixtures, and their native fixture/app comparison is outstanding. The sidebar
background state, held queue, conversation task rows and provider-origin end
lines ([GEN-71](https://linear.app/gencberke/issue/GEN-71)), and the Session
inspector ([GEN-255](https://linear.app/gencberke/issue/GEN-255)) are wired to
real data and await native comparison against `7c427ac`. The
[GEN-251](https://linear.app/gencberke/issue/GEN-251) changed-files line uses
the approved `session-timeline/pending-turn:changesLine` and opens the
Session’s current Changes view. Native comparison is outstanding. The M1 inspector
omits MCP servers and Outputs because neither has an engine source. The remaining
surfaces are compared with this revision when their issues build them.
The side panel uses the approved `side-panel/panel-tabs` Changes and Open page
states for Slice 1 of [GEN-253](https://linear.app/gencberke/issue/GEN-253).
The Open page offers Changes and Files. Files and the read-only viewer use the
approved `files-panel/files` states. Native WebKit verification and comparison
against `7c427ac` are outstanding. Conversation file links, the last General
group (`settings/file-link-settings`), and the reply thumbnail and dialog
(`session-timeline/pending-turn:imageThumbnail` and `imageExpanded`) are connected
in Slice 4. Their native comparison is outstanding.

**Design buff after Codex desktop (2026-11-25).** Against the owner's Codex
references, within the M1 surfaces: a tool run's header hugs its sentence with
the chevron beside it, picks its glyph from its most telling work and no longer
ends a clean run with a check; calls read with a book, pencil or terminal glyph,
and a named file is underlined and opens from its name (`session-timeline/tool-run:exploredAndEdited`).
The Session popover separates its sections with hairlines; the Open page has more
room and larger tiles. At the owner's request the file viewer colors its syntax
with the `syntax-*` tokens instead of the monochrome theme
(`files-panel/files:fileHighlighted`). These states differ from `7c427ac` and
await the owner's look and native comparison
([GEN-249](https://linear.app/gencberke/issue/GEN-249),
[GEN-255](https://linear.app/gencberke/issue/GEN-255),
[GEN-253](https://linear.app/gencberke/issue/GEN-253)).

**Composer, New session and app identity (2026-11-21).** [D-57](../decisions.md#d-57-adopt-the-pill-composer-new-session-canvas-and-solid-app-icon)
pins `17ba7c8` for the pill composer (`composer/pill-composer:session`),
the launch canvas (`new-session/pill-new-session:gitProjectReady` and
`folderWithoutGit`) and the Solid app icon
(`brand/hammerhead-appearances:appearancesInTheDock`). The reference panels use
sample data. The live provider, Project and workspace determine which options
appear. The 960×640 launch canvas and working composer were compared in light
and dark. The icon was compared with the Apple and Finder renders. The native
result awaits owner acceptance on [GEN-188](https://linear.app/gencberke/issue/GEN-188).

**Readable type and frameless composer controls (2026-11-22).** [D-59](../decisions.md#d-59-readable-type-and-one-appearance-system-after-codex-desktop)
revises the composer fixtures in place: `composer/pill-composer` and
`composer/composer` show the 46px bar and frameless controls, and every fixture
uses the system face at the 14px interface size. These revisions await owner
acceptance on [GEN-197](https://linear.app/gencberke/issue/GEN-197) and
[GEN-198](https://linear.app/gencberke/issue/GEN-198).

**Harness rail in the model picker (2026-11-22).** The owner chose option B of
the three drafts on [GEN-192](https://linear.app/gencberke/issue/GEN-192). The
New session fixtures (`new-session/pill-new-session`, `new-session/new-session`,
whose `providerPickerOpen` state now opens the model picker on its rail) drop the
harness chip. The session composer fixtures show the rail with only their own
mark. The drafts' fixture `composer/harness-model-picker` is retired. The
result awaits owner acceptance on GEN-192.

Launch provider checks and setup failures still use `new-session/launch-connection`.
The old Connection details states retired under
[GEN-140](https://linear.app/gencberke/issue/GEN-140).

**States built with the M1 connections:** `new-session/new-session:managedPickerOpen`,
`new-session/launch-connection:managedDetailsOpen` and
`session-list/workspace-session:managed` ([GEN-18](https://linear.app/gencberke/issue/GEN-18));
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
