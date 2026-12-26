# Product

ByteBite Code brings multiple coding agents, harnesses and models into one
desktop workspace. A developer can direct parallel work, delegate across
providers and review changes without juggling separate applications. Each
installation uses the developer's own provider accounts.

## Principles

The owner's daily development work sets priorities. User feedback exposes
problems and contributors can propose solutions. Keep a coherent monochrome
workspace with the hammerhead as its mark. The [style guide](design/STYLEGUIDE.md)
and [surfaces](design/surfaces.md) describe that experience.

**Cheap** means delivering the same reliable result with responsive interaction
and economical use of time, CPU, memory, disk and model allowance. Protect
user control and data first. Keep app-controlled effects predictable under
retries and interruption, even when model outputs vary. Measure the affected
cost and [check the failure path](testing.md#quality-assurance) before claiming
an improvement.

1. **Session first.** The conversation and work history survive app restarts. Resume where the provider supports it. Review diffs, terminals and Git in the context of a Session.
2. **Provider choice.** Each Session stays with its provider. Change its model and options where supported. Title generation can use a separate global provider and model without changing the conversation (D-39).
3. **The engine owns the truth.** Domain state belongs to the engine. The UI holds derived read caches and interaction state.
4. **Small on purpose.** Built for a small group’s daily work. A feature without a place in that work is not built.
5. **First-class providers.** M1 required Codex and Claude Code. The M2 release also supports Antigravity and OpenCode. A delegated task can run on a different provider in its own child Session. Every supported provider is a first-class integration; differences in capabilities are reflected honestly rather than favoring a provider.

## Everyday conversation quality

The conversation is the owner's most frequent workflow. Apply these principles
to the composer, history, tool results, agent instructions and every new reply
surface together. See [D-91](decisions.md#d-91-keep-explanatory-visuals-local-to-the-reply).

- Prefer the simplest answer that explains the result. A visual should clarify
  a choice, relationship or calculation. Avoid decorative output and repeating
  the same information in several formats.
- Keep typing, scrolling, selecting and stopping responsive during generation
  and in long history. Load optional work when it becomes useful. Bound processing,
  reuse existing data and release work when the reader leaves. Compare ordinary
  and demanding cases, including first use, before claiming a performance win.
- Treat provider requests, repeated prompt text, disk reads, memory, CPU and
  package size as real costs. Prefer local interactions. Verify request counts
  and measure costs where they arise. Disclose what has not been measured.
- A tool belongs in the conversation. Respect its existing focus, navigation,
  draft, copy, cancellation and recovery behavior. Preserve the user's place
  and the original result when an enhancement fails. Check the assembled app
  through completion and reopening, including failure and interruption paths.

## Remote access

Local use is account-free. [Remote access](remote-access.md) is opt-in and
requires an account and a separate grant on each host. Choosing a computer in
New Session changes the workspace behind the same controls. On a phone the
browser starts at the Session list and shows one active view with overlay panels.
The selected host owns execution, storage, provider access, files and interactive
shells. Only grant shell access to a device trusted with your OS user account.
The gateway can be self-hosted. It has no provider or project access of its own.

## Desktop updates

On macOS and Windows, people install one local [release](workflows/release.md#signed-app-updates) and
choose Stable or Beta in Settings → General → App updates. App updates are signed
and installed only on request. Provider CLI updates stay independent. The [local Linux packages](platforms.md#local-linux-packages) use manual updates.

## Non-goals

Decided by the owner:

- General desktop sharing, automatic repository replication or waking a sleeping host.
- A standalone local terminal outside a paired workspace.
- Automatically sending usage information or error reports outside the machine.
- Editing a sent message to rerun the session from that point.
- Exporting a session to a file.
- Administrator-managed machine-wide policy.

Switching providers within a session and handing over its context is deferred for possible future consideration.

## Future direction

Browser and computer control, emulator integration and broader MCP, Skill and
plugin support are possibilities for a larger developer workspace. Each needs
a concrete use case and a scope decision. Check the [roadmap](roadmap.md)
and [domain specs](specs/README.md) for current commitments. The
[original inventory](reference/t3code-inventory.md) explains earlier scope.

## Owner

One product owner sets direction and accepts major changes. See the
[decision boundaries](working-agreement.md#owner-decisions-and-agent-decisions)
for choices agents make independently.
