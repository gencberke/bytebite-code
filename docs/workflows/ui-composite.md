# UI composite

Use for creating/changing a composite. Read the relevant [surface](../design/surfaces.md)
and [style-guide](../design/STYLEGUIDE.md) sections. Consult the [Orca map](../reference/orca-screens.md)
and findings only where current design leaves a question; use [reference port](reference-port.md)
if source investigation is needed. Check new capability scope against the inventory.

1. Keep `<feature>-view.ts`, `<feature>-samples.ts` and named state exports in
   `*.fixture.tsx` beside the composite. Views describe presentation, not engine
   state; composites do not import contracts/stores. Screens own the mapping.
2. Follow style-guide layers/tokens. An uncovered value becomes a token in
   `apps/desktop/src/styles/main.css`, with light/dark definitions.
   For new shadcn primitives, run `pnpm dlx shadcn@latest add <name>` in
   `apps/desktop`, use `@/lib/class-names`, remove the `cn` dependency and replace
   `shadow-md`/`shadow-lg` with `shadow-floating` as the guide specifies.
3. Inspect meaningful affected states at a fixed viewport in light/dark, and
   full/reduced motion for animations. Run `pnpm --dir apps/desktop check` and
   other [impact-selected checks](../testing.md). Search touched files for raw
   hex colors, `text-[`, `rounded-[` and `shadow-[`; use approved tokens instead.
4. For an authorized mock-first journey, build design gaps as **pending**
   composites using existing tokens and list them for owner review on the
   [journey board](../journeys.md). Preserve existing approved fixture versions;
   never change a reference to obtain parity.
5. Show the design to the owner; record decisions in surfaces and pin approval
   revision/export/capture in the checkpoint. Record copied/adapted material in
   [third-party notices](../../THIRD_PARTY_NOTICES.md) and residuals in backlog.

Pending composites may make a mock journey walkable; this does not close design
acceptance. The [journey reference chain](ui-parity.md#journey-reference-chain)
keeps fixture/mock and mock/real comparisons distinct.

Composite completion requires approved affected fixtures and passing relevant
checks. Connected features also require their actual native flow and
[UI parity](ui-parity.md); fixture rendering or browser mocks do not prove wiring.
Finish with [documentation closeout](documentation.md).
