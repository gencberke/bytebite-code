# UI parity

Use for visible changes to a connected surface (D-32). Read the affected
[surface rules](../design/surfaces.md), [style guide](../design/STYLEGUIDE.md) and
[checkpoint](../design/ui-implementation-checkpoint.md). New/changed composites
also follow [UI composite](ui-composite.md). UI and engine may share one
implementing session; the design reviewer must be independent of that implementer.

## Process

1. In real mode, identify affected supported states from the spec/contracts. Omit unsupported
   controls without separate advance permission; list each omission for owner
   acceptance of the pass. Never fake a capability or leave a disabled placeholder.
   A supported state without an approved fixture needs design and owner approval.
   Mock mode may simulate current-milestone capabilities, is visibly marked, and
   keeps unsupported/failure states truthful to its capability profile.
2. Pin the approved revision, fixture export and reference capture. Missing approval
   identity requires an owner decision; never invent it or edit the fixture just
   to make implementation appear compliant. An explicitly authorized unattended
   run may pin a provisional working revision and list it for owner review;
   this is not approval.
3. Capture fixture and native app in the same state, viewport and theme, light/dark.
   Use scripted external peers, not live model calls. Cover affected narrow-width,
   motion, real-data, hover/focus/disabled states; extend capture support or record
   gaps. Compare anatomy/order, spacing, size/alignment, type, icons, color, copy,
   surfaces, interaction and motion. Save capture paths in the checkpoint.
4. Classify and fix differences within assigned UI ownership:

   | Cause | Action |
   | --- | --- |
   | Screen adds product markup/layout/copy | Compose the approved composite instead. |
   | Composite lacks a real-data state | Extend its view/fixture with required design approval; preserve the approved baseline. |
   | Engine lacks capability/data | Omit the element, record the engine need and list the difference. |
   | Approved design fails with real data | Show both pictures and a recommendation to the owner. |

5. Run [affected checks](../testing.md) on the assembled app; no automatic full
   suite. Keep tokens and behavior specs consistent; move selectors without
   weakening assertions. Update engine needs/backlog and the checkpoint's distinct
   source, runtime, visual-comparison and owner-acceptance stages.
6. Have an independent reviewer inspect fresh pairs, fix confirmed differences,
   and repeat affected comparisons until none remain unlisted. Show the owner
   matched-state pairs with plain outcomes/questions; record dated decisions.

Done when affected supported states match their approved reference or have
owner-approved differences, relevant checks pass, independent review has no
unlisted difference, and the owner accepts the pairs. A reviewer/test pass alone
is not owner acceptance or proof of the whole shared feature.

## Independent design reviewer protocol

The reviewer did not implement the change and makes no edits, live model calls
or external-state changes. This protocol is harness-independent; the
[Claude wrapper](../../.claude/agents/design-reviewer.md) only configures it.

Work from the brief, relevant design rules, pinned references and fresh app
captures. Open the images; source reading explains causes, not appearance.
Capture missing states through available fixture/native capture tools or report
them unavailable. Compare the dimensions above. Separately note unclear states,
missing feedback, wording/hierarchy and accessibility (contrast, focus order,
target size). An unsupported control's absence is expected: check its capability
boundary/listing and outstanding owner acceptance, never ask to restore a fake.

Report the most visible issue first: plain consequence, surface/state, fixture/app
observations, both capture paths, likely cause with file/line and classification.
List compared, matching and unavailable states. Missing captures or an unapproved
baseline cannot pass.

## Journey reference chain

The approved fixture defines one composite state; an accepted mock journey defines
how shared composites work together. Both sources render the same composites.
Capture fixture/mock pairs for composite parity and mock/real pairs for integrated
journey states, at the same viewport/theme. Identity includes the commit, scenario,
capability profile and captures. Changed shared UI or transitions require fresh
review; earlier acceptance is never silently transferred.

Missing designs may be built as **pending** composites from existing tokens under
an authorized journey assignment. List each in the journey board's owner review
queue. Owner acceptance, independent comparison, mock behavior and real behavior
remain separate; the ongoing mock-first run may proceed while acceptance is pending.
