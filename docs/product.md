# Product

ByteBite Code is a desktop app for directing coding agents. Each user runs a local copy with their own provider accounts. The first public preview is intended for people willing to try it on their own projects and share feedback.

It combines three references:

- **Behavior from T3 Code.** How sessions are managed: projects, sessions, turns, and provider-supported model and option selection.
- **Frame from Capy.** The window's layout and its layering by tone: a darker chrome around one inset panel that holds the work ([D-53](decisions.md#d-53-capys-frame-and-a-tone-based-design-system), [Capy study](design/capy-appearance-study.md)).
- **Primitives from Orca.** Controls, density and UX rules.

The look is ByteBite Code's own: monochrome, with the hammerhead as its mark. The [style guide](design/STYLEGUIDE.md) states its principles and rules. It is a new implementation informed by these references, not a fork of any. The engine is written in Rust; nothing is ported line by line.

## Principles

1. **Session first.** The durable conversation and its work history is the center of the product. Session history must survive app restarts in the first release, and sessions can resume when supported by the provider. Everything else (diffs, terminals, git) is seen through a session.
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
- An in-app iOS Simulator or Android Emulator panel.
- Editing a sent message to rerun the session from that point.
- Exporting a session to a file.
- Administrator-managed machine-wide policy.

Switching providers within a session and handing over its context is deferred for possible future consideration.

Everything else T3 Code does follows its row in [t3code-inventory.md](reference/t3code-inventory.md): Keep defines scope, Later is revisited after the first release, and Cut is excluded. See the [roadmap](roadmap.md) for milestone placement and [status](status.md) for delivery. D-41 explicitly defers exact Revert and the
Session-to-Project move portion of O24 beyond M1; managed projectless launch,
ordinary organization remains in M1. D-43 selects current uncommitted workspace
Changes for the initial diff view; per-Turn diff/checkpoint-comparison UI is not
required. Detailed Git/branch management follows later; the standalone checkpoint
foundation and historical previews are retained.

## Owner

One product owner; the intended users are the owner and at most a few friends. Product questions the docs do not answer go to the owner, not to a guess.
