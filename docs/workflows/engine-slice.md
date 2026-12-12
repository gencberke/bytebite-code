# Engine slice

Read when implementing engine behavior. Use the affected domain [spec](../specs/README.md)
and [architecture](../architecture.md) boundaries; ownership follows the
[working agreement](../working-agreement.md#feature-ownership-and-handoffs).

1. Start from agreed behavior or an authorized extension of an existing spec.
   Unspecified behavior follows T3 Code (D-50): write it into the spec, which is
   `agreed` once no open question remains ([spec workflow](spec.md)). Ask the
   owner only for a departure from it, where it has no answer, or about scope.
2. Change contracts first where needed; generate TypeScript. Agree the UI seam
   before its consumer diverges. Engine and adapter dependencies stay independent.
3. Select [checks by impact](../testing.md#select-checks-by-change-impact) early.
   Reuse external scripted peers for affected failure/cancel/order scenarios;
   use focused engine integration for invariants UI input cannot reliably force.
4. Implement the engine path and connect the view mapping within assigned UI
   ownership. If another session must wire it, record that dependency and handoff;
   the shared feature remains incomplete. One session may implement both sides.
5. Verify the affected native flow on the assembled app; visible changes follow
   [parity](ui-parity.md). Record the selected checks, their results and the gaps
   in the issue's result (D-49).
   Check for [spec drift](spec.md#check-for-drift). Record observed delivery in Linear.
6. Finish as [tracking](tracking.md#working-an-issue) step 3 says. An issue with
   nothing visible is then Done; it does not wait for the owner. A slice pass is
   a partial delivery until its shared behavior and applicable parity are verified.
