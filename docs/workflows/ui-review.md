# Focused UI review

Use for an assigned UI/UX or accessibility review, including the independent
review in [UI parity](ui-parity.md). Select checks for the changed surface and
its actual risks; this is not a mandatory whole-app audit. Review is read-only.
The approved design and behavior specs govern; these checks do not add product
scope or authorize visual changes. For check selection and evidence boundaries,
use [testing](../testing.md); the parity workflow owns visual acceptance.

## Product design

Derive coverage from the user's task. A review of composing includes the
input, attachments and controls even if all listed tickets concern the
cards above them. Ask what might still confuse a user if every ticket
passed. For product-wide work use the [whole-app audit](#whole-app-audit)
and distinguish its coverage from a comparison of changed surfaces.

Before designing an interaction, follow the user's intent from the entry
point through completion and return to earlier work. Identify what they
know, what action they expect next, what can distract them and what a wrong
action costs. Check adjacent screens and other Sessions. Account for partial
data, simultaneous requests, interruption, undo or recovery and keyboard
return. Show the important transition, not just the resting screen.

For a proposed change, give a recommendation with its consequence and
comparable pictures. Offer alternatives only for real tradeoffs. The owner
chooses the experience and visual direction. The agent diagnoses confusion,
accessibility, hierarchy and implementation constraints. Use the existing
plan or issue for the rationale and [parity](ui-parity.md) for acceptance.
Matching a fixture can still leave a usability defect. Flag it without
silently editing the approved design.

## Whole-app audit

Run before M3 and at subsequent milestone reviews. Revisit after broad
changes to shared controls or navigation. Use the existing package for
coverage and outcomes. The main agent coordinates independent Product Design
and [QA](../testing.md#quality-assurance) on the same revision. Plan the
native window budget with the owner under [testing](../testing.md#command-routes).
An audit does not authorize a full native run.

1. Inventory the [surfaces](../design/surfaces.md), fixture exports and
   reachable app states. Classify missing, stale, duplicate, provisional and
   unsupported examples. Check shared demos, themes, narrow widths, long
   content and reduced motion. Keep the approved reference intact.
2. Walk the assembled app across surfaces. Include first run and setup,
   project and workspace selection, composing, streaming, tools, requests,
   delegation, interruption, files and Changes, settings, usage, archive and
   restart. Follow a second Session while the first needs attention. Check
   discoverability, focus, consistent wording and retained work.
3. Compare representative states and every suspected mismatch with
   [paired captures](ui-parity.md#review-screenshots). Distinguish a stale
   fixture, missing capability, implementation defect and flawed design.
   List coverage and skipped states explicitly. A gallery pass alone cannot
   close the audit.
4. Prioritize by user consequence. Give a recommendation, evidence and
   owner question only where needed. Route unresolved findings through
   [issue policy](tracking.md#where-work-belongs). Recheck the affected journey after fixes.

## Start with the affected flow

Identify the user action, supported states and consequences from the brief,
current source and relevant spec. For visual parity, pin the reference and use
the approved design and fresh app captures in matching states as the parity workflow requires.
Inspect success plus applicable pending, disabled, empty, error, retry and cancel
states. Unsupported controls stay absent. A missing fixture, a screenshot or
source alone does not establish connected behavior or acceptance; label
source-level findings as such.

## Interaction and accessibility

- Follow the actual keyboard path into and through the affected control. Check
  visible focus, activation, Escape/dismissal and return to a sensible target.
  Test Enter and Space on focused controls where relevant, including a different
  selected option. Native controls already provide keyboard behavior; custom
  handlers must not accidentally intercept it or submit a previous choice.
- Check that controls have meaningful accessible names and appropriate semantic
  roles, including icon-only actions and form fields. Verify that status and
  error feedback is discoverable without relying on color alone; inspect
  announcements when the affected flow changes asynchronously.
- Check pending and failure behavior against actual state: repeated submission,
  disabled actions, retained input, retry and focus after dismissal or failure.
  For approval Requests, avoid accidental acceptance and preserve provider
  options and their consequences; do not assume a generic yes/no lifecycle.
- Where the surface accepts text, check the affected input path, including paste,
  multiline input or composition where relevant. Check long labels and targets
  at the supported narrow width so focused or actionable controls remain usable.

## Presentation and content

- Compare affected light/dark, color theme and full/reduced-motion states as
  applicable. Check hierarchy, focus visibility, contrast against the actual
  surface, clipping and control reachability; native material needs native
  inspection.
- Check that controls take the height step their role calls for and the shared
  state, focus, motion and surface recipes of the
  [style guide](../design/STYLEGUIDE.md#controls). `pnpm check:ui` covers only
  the mechanical part; it cannot judge a design.
- Check the system the guide's [principles](../design/STYLEGUIDE.md#principles)
  set: surfaces separated by tone, lines only where the guide allows them, no
  filled control on a surface of its own tone, four type sizes and two weights,
  three radii and the 4px spacing rhythm.
- Exercise representative empty, long and Unicode content, paths, Markdown or
  code when the change touches them. Literal content and copy must reflect the
  retained data; any omitted output must remain honestly disclosed. Do not
  treat a proposed truncation or overflow change as an approved design.
- For a timeline or streaming change, distinguish following new output from a
  reader inspecting older content. Exercise the affected prepend, delayed body,
  expansion or recovery path and its reading position; check full copy when the
  change affects content or copy. A static image cannot prove scroll or motion.

## Components and performance

Prefer the existing `components/ui/` primitives (the `components/ui/controls`
fixture shows them together) and composite boundaries. Consider explicit
variants or composition when they remove real conditional complexity; do not
introduce context providers or refactor a component merely to follow a pattern.
Keep engine lifecycle and Request state authoritative at the existing boundary.

For a named responsiveness, rendering or bundle concern, choose a representative
workload and compare measured behavior before and after on the relevant build.
Include input responsiveness and reading-position correctness when affected.
Memoization, caching and virtualization are candidates, not automatic fixes;
check their effect on state, memory and scroll ownership. Server/RSC advice and
arbitrary list-size thresholds do not define this Tauri app's requirements.

## Evidence and report

Use the smallest impact-selected checks. Fixture or browser observations help
inspect a surface; they do not prove the native UI → IPC → engine flow. The
[UI tooling guide](ui-tooling.md) describes optional component previews and
selected pattern checks. The
[native input limits](../testing-native.md#native-fixture-input-limits) explain
why the embedded driver's synthetic Tab and hover are not physical-input proof;
use the applicable [physical cases](../testing-native.md#physical-fixture-acceptance-still-required)
or mark that evidence unverified. Native runs follow the
[test-window rule](../testing.md#command-routes); coordinate with any other
session that is using the native runner.

Report findings by consequence and surface/state, with the relevant source and
observed evidence. Separate source-level risks from reproduced behavior, visual
comparison from functional verification, and all of these from owner acceptance.
List relevant checks that were not possible. For parity, include the paired
capture paths and follow the shared protocol; a reviewer does not implement fixes.

## Reference material

These references informed the project-specific checks above; they are not a
runtime dependency or an instruction to fetch and apply upstream rules on every
review. Source and license details are in [third-party notices](../../THIRD_PARTY_NOTICES.md).

- [Web Interface Guidelines, pinned revision](https://github.com/vercel-labs/web-interface-guidelines/blob/434b7f91364665f2f733b310ec54809bf8f37937/command.md).
- [React composition guidance, pinned revision](https://github.com/vercel-labs/agent-skills/tree/1a2c79d4e6c4a2283dc2c614b6538cbe1ed5ca62/skills/composition-patterns) and [React performance guidance, same revision](https://github.com/vercel-labs/agent-skills/tree/1a2c79d4e6c4a2283dc2c614b6538cbe1ed5ca62/skills/react-best-practices).
- [shadcn/ui documentation](https://ui.shadcn.com/docs) for a specific primitive
  when needed; ByteBite Code's [style guide](../design/STYLEGUIDE.md) and existing
  wrappers govern local tokens and usage.
