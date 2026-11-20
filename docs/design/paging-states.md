# Paging loading draft

Status: draft v2, 2026-11-13. The owner rejected the first eight-state preview
and clarified the intended interaction (D-38). This replacement is not yet an
approved fixture or native-app evidence. It settles the flow, not the look:
visual details follow the current [style guide](STYLEGUIDE.md), and the linked
preview predates the 2026-11-20 redesign
([D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)).

## Only proposed flow

1. A long conversation opens with its latest 2–3 Turns; the initial default is three.
2. Scroll upward to the top of those loaded Turns.
3. A small spinner and/or `Loading older messages…` appears at that top edge.
4. The preceding Turn is prepended in ordinary order; the visible reading
   anchor stays in place. Continuing upward repeats this behavior.

There is no body-part picker, Previous/Next message/diff control, copy-job UI,
copy ceiling, approval redesign or new full-screen state in this proposal.
The [spec](../specs/paged-history.md) and [contract](../specs/paged-history-contract.md)
remain technical drafts; implementation is not dispatched.

## Preview and disposition

The replacement is a single scrollable conversation preview, not a state menu.
Its loading row is quiet, uses existing chat typography/tokens, and disappears
after a read. A demo action outside the product may simulate upward scrolling;
that action is not an application button. Sample Turn numbers/content are
illustrative. Original application composites/fixtures are unchanged.

The first preview and its checks remain under `artifacts/paging-design/` as
**rejected v1**, with the pre-correction documents preserved there. Those checks
do not approve its design or revive its broader scope. Replacement evidence is
under [`artifacts/paging-design/upward-loading`](../../artifacts/paging-design/upward-loading/paging-top-loading.html).
The [plan](../plans/paged-history-brief.md) records current preview checks/limits.
Review the small loading cue before application implementation; all unrelated
baseline/parity decisions remain in the [checkpoint](ui-implementation-checkpoint.md).
