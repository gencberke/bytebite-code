# UI system and design acceptance

> Archived 2026-11-20. Historical record, not a current plan or authority. Superseded by the D-53 redesign and the native fixture/app comparison in [GEN-130](https://linear.app/gencberke/issue/GEN-130).

Status: queued

Prepare comparable fixture and native evidence for the
[GEN-63](https://linear.app/gencberke/issue/GEN-63) UI system and its
[GEN-30](https://linear.app/gencberke/issue/GEN-30) design walkthrough. Use the
full GEN-30 checklist. The shared fixture revision remains provisional until
the owner accepts it. The owner can review the same evidence bundle for
[GEN-15](https://linear.app/gencberke/issue/GEN-15) provider controls and
[GEN-47](https://linear.app/gencberke/issue/GEN-47) Appearance.

The 2026-11-20 redesign ([D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system))
changed every fixture this plan prepares evidence for. Its native comparison
is [GEN-130](https://linear.app/gencberke/issue/GEN-130); evidence captured
before the redesign does not count for the new look, and the steps below apply
to the redesigned fixtures.

## Implementation order and ownership

1. Pick and record the assembled source, fixture exports, viewport and theme.
   Start with the [checkpoint](../design/ui-implementation-checkpoint.md) and
   recapture affected pairs on the assembled build. Reuse earlier evidence
   with its exact build and scope.
2. In `tests/native/provider-state.mjs`, capture the open Session provider
   picker on a scripted check failure before retry. Assert the disabled row and
   its visible reason. Compare light and dark with
   `new-session/new-session:providerPickerOpen` and record differences in
   the provider label and sample reason.
3. Capture `composer/composer:attachments` and the
   `settings/application-settings:log` and
   `settings/provider-management:editBound` fixtures in native WebKit. Check
   remove hit targets and adjacent tiles, and initial versus intentional Close
   focus. The real source has no attachment intake, diagnostics log or provider
   management dialog. Only fixture or native mock evidence applies to those
   exact states. Link the later connected checks to their feature issues.
4. Use scripted `CS1` and `WM-Codex`/`WM-Claude` captures for the provider
   and mode controls and `appearance` for Motion and the Transparency note.
   A visible, isolated pass is needed for physical focus, hover, native
   material or actual motion timing where the walkthrough includes them.

The evidence implementer owns the affected native capture cases and recorded
comparison evidence. The current Codex session owns the handoff. The
[parity workflow](../workflows/ui-parity.md) requires an independent reviewer
for fresh pairs. The owner approves the baseline and differences. Product
UI changes discovered in comparison use their own agreed scope.

## Acceptance and checks

- Build once from the recorded source and run affected cases serially with
  scripted external providers. Use `--built` only when the binary matches.
  Verify that each selected case actually ran and produced its required images.
- Pair supported app and fixture states at the same theme, width and state.
  Record mismatches, unsupported product paths and checks requiring physical
  input. Label provisional captures accurately.
- Run `pnpm check:ui` for any affected UI and selected native cases. Follow
  the [native guide](../testing-native.md) for focus, mock and visual limitations.
  The owner approves or lists changes before the fixture revision is pinned.

## Implementation review

Not applicable to the evidence-only handoff. Independent visual review and the
owner's decisions are recorded in the checkpoint.
