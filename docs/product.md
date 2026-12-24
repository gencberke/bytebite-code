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

1. **Session first.1. **Session first.** The durable conversation and its work history is the center of the product. Session history must survive app restarts in the first release, and sessions can resume when supported by the provider. Everything else (diffs, terminals, git) is seen through a session.
2. **Provider choice.** In the currently planned releases, a session stays with its provider. Within the session, the user can change the model and options such as reasoning effort when the provider supports them. Title generation is a separate application operation and may use the one globally selected provider/model without changing the session's provider or conversation (D-39).
3. **The engine owns the truth.** In the real product, domain state belongs to the engine; the UI holds derived read caches and interaction state. Development uses the real app and fixture previews (D-42). The separate mock entry is retired (D-56).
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

## Desktop updates

People install one local [release](workflows/release.md#signed-app-updates) and
choose Stable or Beta in Settings → General → App updates. App updates are signed
and installed only on request. Provider CLI updates stay independent.

## Non-goals

Decided by the owner:

- Running or controlling the app across machines: remote access, tunnels, pairing, a hosted web client, a mobile client.
- Opening a user-operated terminal inside ByteBite Code.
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
