# UI parity

Use for visible changes to a connected surface (D-32). Read the affected
[surface rules](../design/surfaces.md), [style guide](../design/STYLEGUIDE.md) and
[checkpoint](../design/ui-implementation-checkpoint.md). Use the checkpoint pin
for the affected surface. Its shared baseline is the fixture redesign approved
under [D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system) and
accepted with native pairs on [GEN-130](https://linear.app/gencberke/issue/GEN-130).
Later fixture revisions stay provisional for the changed states until the owner
accepts them. New or changed composites
also follow [UI composite](ui-composite.md). UI and engine may share one
implementing session. A major redesign, new surface or new composite needs a design reviewer who is
independent of that implementer; for other visible changes, including a new
state of an existing composite, the implementer compares the pairs (D-48). The
standard is the same in both cases.

## Process

1. In real mode, identify affected supported states from the spec/contracts. Omit unsupported
   controls without separate advance permission; list each omission for owner
   acceptance of the pass. Never fake a capability or leave a disabled placeholder.
   A supported state without an approved fixture needs design and owner approval:
   build it as a pending composite, list it on the issue and let it reach the
   owner In Review with the rest. Do not stop to ask first. The pending fixture
   state you built is then what the app is compared with; say so with the pairs.
2. Pin the approved revision, fixture export and reference capture. Where the
   checkpoint shows no approved revision for the surface, compare against the
   current fixture as a provisional working revision, name its commit with the
   pairs and list it for the owner. This is not approval; the owner's acceptance
   of the pairs approves those states only. Never invent approval or edit the
   fixture just to make implementation appear compliant.
3. Capture fixture and native app in the same state, viewport and theme: light/dark,
   and Warm/Cool when the change touches color.
   Use scripted external peers, not live model calls. Cover affected narrow-width,
   motion, real-data, hover/focus/disabled states; extend capture support or record
   gaps. Compare anatomy/order, spacing, size/alignment, type, icons, color, copy,
   surfaces, interaction and motion, and whether controls follow the style guide's
   [controls, states, motion and surfaces](../design/STYLEGUIDE.md#controls).
4. Classify and fix differences within assigned UI ownership:

   | Cause | Action |
   | --- | --- |
   | Screen adds product markup/layout/copy | Compose the approved composite instead. |
   | Composite lacks a real-data state | Extend its view/fixture with required design approval; preserve the approved baseline. |
   | Engine lacks capability/data | Omit the element, record the engine need and list the difference. |
   | Approved design fails with real data | Show both pictures and a recommendation to the owner. |

5. Run [affected checks](../testing.md) on the assembled app, including
   `pnpm check:ui`; no automatic full suite. Keep tokens and behavior specs
   consistent; move selectors without weakening assertions. Update engine needs.
   In the checkpoint change only the surface's pinned revision and its current
   state; add no account of the pass, which belongs in the issue's result.
6. Inspect fresh pairs with an independent reviewer where required above.
   Fix confirmed differences and repeat affected comparisons until none remain unlisted. Put the [review screenshots](#review-screenshots) and
   plain outcomes or questions on the issue and move it to In Review for the owner
   ([tracking](tracking.md#issues-with-visible-ui)); record dated decisions.

Done when affected supported states match their approved reference or have
owner-approved differences, relevant checks pass, the comparison (independent
where required) has no unlisted difference, and the owner accepts the pairs. A reviewer/test pass alone
is not owner acceptance or proof of the whole shared feature.

## Review screenshots

In the **Result** of each Linear issue that changes visible UI, embed a
**Target** and a **Test app** screenshot together for each affected surface and
state being reviewed. Use the same state, viewport and theme, and frame the
affected area the same way. Name the fixture or design revision and the tested
build. Mark provisional targets and any missing captures explicitly. In a shared
review, link from the package checklist to the issue that holds each pair.

## Independent design reviewer protocol

The reviewer did not implement the change and makes no edits, live model calls
or external-state changes. This protocol is harness-independent; the
[Claude wrapper](../../.claude/agents/design-reviewer.md) only configures it.

Work from the brief, relevant design rules, pinned references and fresh app
captures. Open the images; source reading explains causes, not appearance.
Capture missing states through available fixture/native capture tools or report
them unavailable. Compare the dimensions above. Separately note unclear states,
missing feedback, wording/hierarchy and accessibility (contrast, focus order,
target size). Use the relevant [focused UI review checks](ui-review.md) for the
assigned states; they do not turn every review into a full audit. An unsupported
control's absence is expected: check its capability boundary/listing and
outstanding owner acceptance, never ask to restore a fake.

Report the most visible issue first: plain consequence, surface/state, fixture/app
observations, both capture paths, likely cause with file/line and classification.
List compared, matching and unavailable states. Missing captures cannot pass.
Against a provisional revision, report the comparison and say that the baseline
is unapproved; the design itself still waits for the owner.

## Journey reference chain

The approved fixture defines a composite state. Compare fixture and real app in
the same state, viewport and theme; identify the revision and captures. Changed
shared UI or transitions require fresh review; earlier acceptance is never silently
transferred. Historical mock journey references and their evidence remain recorded,
but mock acceptance is not a prerequisite for real integration.

Missing designs may be built as **pending** composites from existing tokens for
the issue being worked. List each on the feature's Linear issue and
move it to In Review for the owner ([tracking](tracking.md)). Owner acceptance, independent comparison and real behavior remain separate;
an authorized provisional baseline is not owner approval.
