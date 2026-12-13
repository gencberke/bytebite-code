# UI composite

Use for creating/changing a composite. Read the relevant [surface](../design/surfaces.md)
and [style-guide](../design/STYLEGUIDE.md) sections, starting from the guide's
[principles](../design/STYLEGUIDE.md#principles). For the frame and the layering, the
[Capy study](../design/capy-appearance-study.md) says why. Consult the [Orca map](../reference/orca-screens.md)
and findings only where current design leaves a question; use [reference port](reference-port.md)
if source investigation is needed. Check new capability scope against the inventory.

1. Keep `<feature>-view.ts`, `<feature>-samples.ts` and named state exports in
   `*.fixture.tsx` beside the composite. Views describe presentation, not engine
   state; composites do not import contracts/stores. Screens own the mapping.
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
   [impact-selected checks](../testing.md). `node scripts/ui-capture.mjs` gives
   before/after pictures of the design against itself; they are not parity evidence.
4. Build design gaps as **pending**
   composites using existing tokens and list them for owner review on the
   feature's Linear issue ([tracking](tracking.md)). Preserve existing approved fixture versions;
   never change a reference to obtain parity.
5. Show the design to the owner through the issue: put its pictures in the
   result, move it to In Review and continue with other work
   ([tracking](tracking.md#issues-with-visible-ui)). When the owner accepts,
   record decisions in surfaces and pin approval
   revision/export/capture in the checkpoint. Record copied/adapted material in
   [third-party notices](../../THIRD_PARTY_NOTICES.md) and route residual work
   through the [issue policy](tracking.md#where-work-belongs).
6. Keep every fixture on today's design (GEN-307). A fixture that shows another
   composite, such as the composer under a timeline, takes it from its shared
   demo (`ComposerDemo`, `NewSessionDemo`, `PanelTabsDemo`, `StatusBarDemo`),
   which composes it as the screens do, so a change reaches every fixture at
   once. When the owner accepts a revision that replaces a design, move the
   fixtures that show the old one onto it and retire the superseded states in
   the same change; the checkpoint's commit pins keep the old pictures. A
   design for something not built yet says so in its fixture's comment.

Pending composites do not close design acceptance. The
[journey reference chain](ui-parity.md#journey-reference-chain) keeps fixture
comparison and real behavior distinct.

Composite completion requires approved affected fixtures and passing relevant
checks; until the owner approves, the issue waits In Review and the agent does
not. Connected features also require their actual native flow and
[UI parity](ui-parity.md); fixture rendering or browser mocks do not prove wiring.
Finish with [documentation closeout](documentation.md).
