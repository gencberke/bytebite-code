# UI composite

Use for creating/changing a composite. Read the relevant [surface](../design/surfaces.md)
and [style-guide](../design/STYLEGUIDE.md) sections, starting from the guide's
[principles](../design/STYLEGUIDE.md#principles). Resolve gaps through the
[product design review](ui-review.md#product-design).

1. Keep presentation separate from engine state. Screens map data and
   composites avoid contracts and stores. For reusable controls and states
   that are difficult to reproduce, keep `<feature>-view.ts`, samples and
   named `*.fixture.tsx` exports together. Compose shared examples from
   one demo. Ordinary reachable states can use the app directly.
2. Build from the `components/ui/` primitives, the style guide's
   [control scale](../design/STYLEGUIDE.md#controls) and its state, motion and
   surface recipes first. Consider compatible ready-made libraries before custom
   generic UI, and record actual compatibility, adaptation and deletion evidence
   for the choice. Follow style-guide layers/tokens. An uncovered value becomes
   a token in `apps/desktop/src/styles/main.css`, with light/dark definitions.
   For new shadcn primitives, run `pnpm dlx shadcn@latest add <name>` in
   `apps/desktop`, use `@/lib/class-names`, remove the `cn` dependency and replace
   `shadow-md`/`shadow-lg` with `shadow-floating`, then put the primitive on the
   system as the guide's [Components](../design/STYLEGUIDE.md#components) section says.
3. Inspect meaningful affected states at a fixed viewport in light/dark, in the
   color themes when color changes, and full/reduced motion for animations. Run
   `pnpm check:ui` (fix a finding, or justify it with `ui-check-ignore` on the
   line), `pnpm --dir apps/desktop check` and other
   [impact-selected checks](../testing.md). [List affected previews](ui-tooling.md#affected-previews).
   `node scripts/ui-capture.mjs --affected` gives
   before/after pictures of the design against itself; they are not parity evidence.
4. Preview new designs in isolation before integration. Label temporary
   prototypes with purpose and scope. Show the owner the [pictures](ui-parity.md#review-screenshots)
   and proposed interaction. Preserve the approved reference while a choice
   is pending. Record accepted decisions in [surfaces](../design/surfaces.md)
   and pin the reference. Record adapted material in [notices](../../THIRD_PARTY_NOTICES.md).
5. Verify the assembled native flow with [UI parity](ui-parity.md).
   A fixture or browser mock cannot establish connected behavior.
6. Keep retained demos aligned with the accepted design. At handoff, retire
   superseded proposals only after preserving the approved reference and
   checking imports, gallery entries, tests, capture scripts and outstanding
   comparisons. If removal needs separate work, mark the old example historical
   and link the follow-up. Never remove a shared dependency to close a review.
