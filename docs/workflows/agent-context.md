# Maintaining agent context

Could an agent following today's instructions or tool replies make a wrong
choice or miss a new action after this change? If the answer is no, stop here. A layout
change, an internal refactor or a new model already handled by the catalog
needs no context update, extra check or report.

## Follow the changed decision

Pick the relevant row. Compare what the agent receives with what the app
actually accepts or returns. Fix the information where the agent needs it.

| What changed | Where to look |
| --- | --- |
| A model, provider or CLI changes available choices | Follow [provider discovery](../specs/provider-checks.md#startup-and-results) through the adapter to [capabilities](../../crates/bytebite-code-engine/src/agent_calls.rs) and selection. Check a changed format for silently dropped models or unsupported options. Keep model names and limits dynamic. |
| A tool, feature or permission changes what the agent can do | Compare the [advertised tools](../../crates/bytebite-code-agent-endpoint/src/mcp_protocol.rs), [call types](../../crates/bytebite-code-contracts/src/agent_calls.rs) and engine decision. Check defaults and what the agent is told when the action is unavailable. |
| A result, notice or recovery action changes | Follow the affected [delivery path](../specs/session-delegation.md#result-delivery). Can the recipient tell who sent it, whether it is complete and what to do next? |
| A first-action rule or how a provider delivers instructions changes | Check the [role introduction and provider delivery](../specs/session-delegation.md#what-an-agent-is-told-about-where-it-runs) for the affected role or feature setting. Keep the short prefix for essentials. |

Prefer a local correction over adding to every Session's introduction.
For example, if children gain separate folders, explain the default and how
to select isolation in `delegate`. Moving the Subagents panel changes nothing
the model needs to know.

## Verify only the affected claim

Reuse the [behavior check](../testing.md#change-to-check-selection) already
selected for the change. If it leaves a specific risk uncovered, exercise
that case. For a tool name change, the existing endpoint test compares
`tools/list` with the names recognized by providers.

```sh
cargo test -p bytebite-code-agent-endpoint --test endpoint the_protocol_requests_are_answered_for_an_accepted_credential -- --exact
```

This comparison cannot tell whether the advice is still true. Update the
owning spec if the behavior changed. Flag any remaining uncertainty in the
usual handoff. No separate audit, live model call or sign-off is required
by this workflow.
