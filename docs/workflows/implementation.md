# Implementing a change

Read this when editing application code. Start with the authorized outcome,
the affected spec and the real entry point. Follow success, failure and
recovery across the affected layers. When a cause is shared, check which
other callers expose it. For example, a delivery fix may also affect Retry,
restart and the number of provider requests. Verify the relevant branches.

| Concern | Where to start |
| --- | --- |
| Session or Turn behavior, persistence, ordering and recovery | The domain [spec](../specs/README.md) and [engine workflow](engine-slice.md). The engine owns canonical transitions, receipts and durable state. |
| Provider capabilities and process lifetime | The [architecture map](../architecture.md) and provider specs. Adapters translate provider events and manage their own protocol details. Reuse the runtime ownership and shutdown paths. |
| A feature, model or provider change affects an agent's choices or input | Follow the affected path in [Agent context](agent-context.md). |
| GPUI desktop | Start at the [native ownership map](../reference/native-rust-ownership.md). Trace window actions through the client to the engine. Check the [assembled GPUI app](../../tests/native-rust/README.md#check-a-local-workflow). |
| Rust to Tauri desktop boundary | The [UI and engine seam](../architecture.md#ui-and-engine-seam). Modify Rust contracts and generate TypeScript. The host and real source transport those contracts. |
| Tauri state and presentation | The existing feature source, screen mapping and composite. [Style guide layers](../design/STYLEGUIDE.md#layers) explain where view types, markup and copy belong. Use the [parity workflow](ui-parity.md) when a result is visible. |

## While implementing

- Change the smallest owner that can enforce the behavior for all affected
  callers. Reuse domain types, state owners and shared controls. Add a boundary
  when an existing responsibility or dependency warrants it.
- Use the domain's terms in code. Name a new module by the behavior it owns.
- Keep provider I/O, durable writes and UI projection in their respective
  layers. Preserve commit-before-publication, cancellation, retry and
  stale-response fences where the flow relies on them. An admission receipt
  and a finished operation represent different states.
- Check existing saved data and active callers when a contract or setting
  changes. Preserve literal content, reading position, keyboard focus and
  supported capability states when touching those surfaces.

## Before handing off

Read the diff from its normal entry point and [check for spec drift](spec.md#check-for-drift). Check the user outcome and the
failure path affected by the change. Select [checks by impact](../testing.md#select-checks-by-change-impact)
and record the observed result and gaps on the package or in the commit
for a small change without an issue. Update the owning spec or design when
the accepted behavior changes.
