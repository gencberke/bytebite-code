# Journey development

Owner-agreed method (D-42, superseding the mandatory mock-first sequence of
D-40). Find each journey and its research in the [dossier index](../reference/README.md#m1-journey-dossiers).
[Status](../status.md) summarizes the current app, and Linear owns tasks and
their state ([tracking](tracking.md)). The [journey record](../journeys.md)
holds historical observations. Later evidence is the issue's result (D-49).

## The journey loop

A connected product journey, its states and transitions remain the unit of
development and acceptance. Start with the [product design review](ui-review.md#product-design). Research the relevant behavior and design before
choices; use existing dossiers proportionally. Design affected states as fixture
previews, then integrate through the real UI, host, engine and SQLite. Reuse
`AppShell`, composites, tokens and the real connection. Only the external provider
may be scripted for repeatable development and native acceptance.

Verify affected native flows, actual effects and fixture/app parity; keep design
review, owner acceptance and behavior evidence distinct. Close the journey on the
assembled app and route residuals through the [issue policy](tracking.md#where-work-belongs). If a
real limitation conflicts with an accepted experience, present the evidence and agree a change;
do not quietly weaken the reference. A future-milestone fixture does not bring
that capability forward. Small fixes with settled behavior need focused checks,
not a new plan.

The mock world, its browser entry and its native suite are retired (D-56,
removed under GEN-173). Add no product simulation. Preserve source ports, narrow test doubles and recorded evidence.
Historical mock acceptance is not a
mandatory gate for real integration.

## Design and engine on separate tracks

Design and engine work may advance at different times and in different
sessions. A feature is finished only where they meet: the real app showing the
approved design with real data.

| Track | Produces | Complete when |
| --- | --- | --- |
| Design | Composite and fixture states, viewed in the gallery or Cosmos ([UI composite](ui-composite.md)) | The owner approves the states and the approved revision is pinned in the [checkpoint](../design/ui-implementation-checkpoint.md) |
| Engine | Agreed spec, generated contracts, engine behavior ([engine slice](engine-slice.md)) | Real-store and process checks pass for the affected behavior |
| Connection | The screen maps real data onto the approved composite | The affected native flow passes, fixture and app match in the same states ([UI parity](ui-parity.md)) and the owner accepts the pairs |

- The approved fixture is the contract. The screen maps and composes; it adds no
  markup, layout or copy of its own. Whichever track runs second adapts to the
  first through the agreed view shape, not by bending the design in the screen.
- Design first: write what the design needs from the engine in
  [engine needs](../design/engine-needs.md). Until the engine supplies it, the
  real app leaves the element out; it never fakes it or shows a disabled
  placeholder.
- Engine first: the real app shows only what an approved or pending composite
  covers. A missing state is built as a pending composite and listed for the
  owner; it is not improvised inside the screen.
- When real data does not fit the approved design, show the owner both pictures
  and a recommendation. Do not edit the fixture to hide the difference and do
  not quietly diverge in the app.
- A later change on either track reopens parity for the states it touches, not
  for the whole surface.

In Linear the feature issue is the user-visible result and stays open until the
connection is accepted. Design or engine work done ahead can share the package
checklist or be a sub-issue when it needs independent tracking
([issue policy](tracking.md#where-work-belongs)). The feature closes after its combined acceptance
([tracking](tracking.md#issues-with-visible-ui)).

## Research protocol

For a new feature, check existing decisions, the nearest flow and any prior
work first. Identify the unresolved choice, who it affects and how a wrong
choice would fail. Scale investigation to that risk.

Use [T3 Code](reference-port.md), other products, official documentation or
a small experiment where they can answer the question. Compare credible
alternatives against ByteBite Code's interaction patterns, provider limits,
operating cost and recovery. Recommend one and explain the tradeoff.
Follow the [decision boundaries](../working-agreement.md#owner-decisions-and-agent-decisions).

Put the settled behavior in the domain spec. Keep reusable findings with
their source and revision in [references](../reference/README.md).
A routine choice needs no separate report. Preserve attribution for any
material adapted from elsewhere.

## Reference and evidence rules

- Approved fixtures are visual contracts for their composite states. Preserve the
  approved baseline; a provisional working revision is not owner approval.
- An accepted reference retains its commit, state or scenario, capability profile
  where applicable, and captures. Changed UI or transitions require fresh review;
  earlier approval does not silently transfer.
- Design gaps follow [UI composite](ui-composite.md) and remain pending until
  owner acceptance. Real controls expose only supported capabilities (D-32).
- Historical mock behavior, real behavior, visual comparison and owner acceptance
  are separate evidence classes. Neither screenshots nor shared components prove
  provider, storage or process behavior.
