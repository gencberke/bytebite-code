# UI parity

Use the affected [surface](../design/surfaces.md), [style rules](../design/STYLEGUIDE.md)
and [checkpoint](../design/ui-implementation-checkpoint.md). A new surface,
new composite or major redesign requires [independent review](#independent-design-reviewer-protocol).
For other changes the implementer compares the result (D-96).

## Choose the reference

For the GPUI migration compare with `0.4.1-beta.1`, the [approved changes](../plans/native-rust-desktop.md#approved-designs-1-january)
and [visual checkpoint](../design/ui-implementation-checkpoint.md).
Compare the same state in the actual GPUI window on each target.

- **Other existing screens.** Compare with the latest installed release in the same
  state. Name its version and say if a newer release exists. Only look at the
  owner's installed app: send nothing and change no settings or data. For
  captures, prefer the same release with its own store and synthetic data.
- **Newly approved designs.** Use the approved image or pinned revision until
  that design ships and is installed.
- **Fixtures.** Use them to open a state. A matching fixture alone does not
  prove parity, because fixtures can fall behind the app.

If the installed screen has a defect or departs from an approved design,
report the difference instead of copying it.

## Process

1. Identify supported states and the approved target. For an alignment fix
   or restoration of approved behavior, go straight to the affected app state.
   If a capability is missing, omit its control and record the engine need.
   Never fake it.
2. For a new design, [preview the composite](ui-composite.md) before integration.
   Show the proposed interaction and get the owner's decision on a new visual
   direction. Label any explicitly authorized provisional comparison. Never
   alter the reference to make the app appear compliant.
3. Compare against the [chosen reference](#choose-the-reference) in the same state, viewport and theme.
   Use a fresh app capture with scripted external peers. Check light and dark,
   Warm and Cool for color changes, and affected widths, focus, hover, disabled,
   motion and real-data states. Record missing evidence.
4. Inspect structure, spacing, type, icons, copy, color and interaction. Screens
   only map and compose. Fix layout in the composite. If real data breaks the
   approved design, show both images with a recommendation.
5. Run [affected checks](../testing.md), including `pnpm check:ui` and the
   native flow. Keep selectors effective and update affected design and
   engine requirements. Pin an accepted change in the checkpoint.
6. Resolve comparison findings, repeating only affected checks. A matching
   correction closes on evidence. Send outstanding owner choices through
   [tracking](tracking.md#issues-with-visible-ui). Unverified implementation
   stays with the implementer.

## Review screenshots

Label **Design preview** or **Approved target** and **App preview**, with
revision, tested build and state. For corrections use **Before** and **After**
alongside the approved target. Match framing. Name any provisional states
or missing captures. Share comparable pictures in the issue result, PR or
session as appropriate. Use synthetic data and remove private identifiers.

Pin each approved state in the [checkpoint](../design/ui-implementation-checkpoint.md)
with its revision, viewport, theme and reproducible fixture export when available.
For a new visual direction or a state that cannot be reproduced, keep a compact,
sanitized representative image in `docs/images/`. Add variants only for material
differences. Keep comparison batches and high-resolution captures in the
review record. An ignored local folder alone cannot serve as a durable reference.
If an older reference is unavailable, recover the pinned revision or record
the gap. Never present a new capture as historical approval.

## Independent design reviewer protocol

The reviewer did not implement the change and makes no edits, live model calls
or external-state changes. This protocol is harness-independent; the
[Claude wrapper](../../.claude/agents/design-reviewer.md) only configures it.

Work from the brief, relevant design rules, [chosen references](#choose-the-reference) and fresh app
captures. Open the images; source reading explains causes, not appearance.
Capture missing states through available fixture/native capture tools or report
them unavailable. Compare the dimensions above. Separately note unclear states,
missing feedback, wording/hierarchy and accessibility (contrast, focus order,
target size). Use the relevant [focused UI review checks](ui-review.md) for the
assigned states; they do not turn every review into a full audit. An unsupported
control's absence is expected: check its capability boundary/listing and
outstanding owner acceptance, never ask to restore a fake.

Report the most visible issue first: plain consequence, surface/state, target and app
observations, both capture paths, likely cause with file/line and classification.
List compared, matching and unavailable states. Missing captures cannot pass.
Against a provisional revision, report the comparison and say that the baseline
is unapproved; the design itself still waits for the owner.

## Journey reference chain

The pinned design defines a composite state. Recheck affected states when
a shared control or transition changes. A preview shows design, the native
flow demonstrates behavior and the owner decides any unapproved direction.
Historical mock acceptance is not a prerequisite for integration.
