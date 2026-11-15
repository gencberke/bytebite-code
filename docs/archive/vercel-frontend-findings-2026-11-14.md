# Vercel frontend tools assessment for Sphyrna

Research date: 2026-11-14. Status: research and recommendations; no adoption decision or implementation authorization.

## Recommendation

Use Vercel's frontend guidance selectively in Sphyrna's development and review workflow. The strongest candidates are Web Design Guidelines, React Composition Patterns, the shadcn/ui skill and the React-specific parts of React Best Practices. Evaluate Streamdown in a bounded rendering experiment before adding a runtime dependency. Use current shadcn AI Elements patterns as references for individual surfaces.

The existing React/Vite/Tauri frontend and Rust engine remain a good fit for the documented product. This assessment identifies no concrete need to introduce Next.js, AI SDK, a generative UI runtime or Vercel hosting. That is a project-fit judgment, not a claim that those tools cannot work with Tauri.

## Scope and evidence

The assessment covers visual design, interaction and accessibility, component APIs, streaming content, frontend state and engine integration, performance, tooling and verification. It compares official product documentation and public source files with Sphyrna's current documentation and selected implementation paths. It is not an exhaustive audit of every component or a measured performance comparison.

Project inputs:

- [Product](../product.md), [architecture](../architecture.md), [working agreement](../working-agreement.md) and [testing policy](../testing.md).
- [UI style guide](../design/STYLEGUIDE.md), [UI backlog](../design/ui-backlog.md), [engine needs](../design/engine-needs.md) and [screen review rubric](../design/orca-reference/ux-review-rubric.md).
- [Frontend dependencies](../../apps/desktop/package.json) and [shadcn configuration](../../apps/desktop/components.json).
- [Engine connection](../../apps/desktop/src/screens/engine-connection.ts), [Session screen](../../apps/desktop/src/screens/session-screen.tsx), [AppShell](../../apps/desktop/src/components/app-shell/app-shell.tsx) and [SessionView](../../apps/desktop/src/components/session-view/session-view.tsx).
- [ChatMarkdown](../../apps/desktop/src/components/session-timeline/chat-markdown.tsx), [AssistantMessage](../../apps/desktop/src/components/session-timeline/assistant-message.tsx) and [paced text rendering](../../apps/desktop/src/components/session-timeline/use-paced-text.ts).

Sources below are mutable upstream pages inspected on the research date. Installation should review and pin the selected source revision or package version. No upstream source files are vendored in this report.

## Skills and development guidance

| Candidate | Upstream capability | Sphyrna assessment | Priority |
| --- | --- | --- | --- |
| [Web Design Guidelines](https://github.com/vercel-labs/agent-skills/tree/main/skills/web-design-guidelines) | UI review guidance spanning accessibility, focus, forms, motion and interaction. | Strong complement to the existing style guide and screen rubric. Start with pending keyboard and focus inspection. | High |
| [React Composition Patterns](https://github.com/vercel-labs/agent-skills/tree/main/skills/composition-patterns) | Compound components, explicit variants, composition and state interfaces. | Useful for Composer, Requests and shell APIs when complexity grows. Apply where it improves an actual API; avoid speculative refactoring. | High |
| [shadcn/ui skill](https://ui.shadcn.com/docs/skills) | Reads project configuration and supplies component, CLI, theming and composition guidance. | Direct fit with the existing Radix, Lucide, CSS-variable and Tailwind setup. Local token and primitive rules remain authoritative. | High |
| [React Best Practices](https://github.com/vercel-labs/agent-skills/tree/main/skills/react-best-practices) | React and Next.js performance guidance across loading, rendering, bundles and asynchronous work. | Useful for streaming timeline and expensive rendering. Exclude server/RSC assumptions and adapt Next-specific examples to Vite. | High, filtered |
| [Building Components](https://github.com/vercel/components.build) | Accessible and composable component design, typing, tokens and controlled state. | Useful reference for primitive wrappers and composite APIs. Substantial overlap with shadcn and composition guidance. | Medium |
| [React View Transitions](https://github.com/vercel-labs/agent-skills) | Guidance for React transitions and motion. | Consider only for an agreed interaction and verified target WebKit support. Existing reduced-motion behavior must remain intact. | Later |
| Writing guidelines | Vercel's documentation voice and structure guidance. | Limited incremental value because Sphyrna already defines language, terminology and writing ownership. | Low |

The [Skills CLI](https://github.com/vercel-labs/skills) is an installation and discovery tool, not a frontend library. Its directory includes community material as well as Vercel-maintained skills. Verify the repository owner and contents of each selected skill rather than treating directory presence as Vercel authorship.

### Applying guidance without changing product policy

External skills supplement the repository's rules. They do not authorize product scope, new visual choices or architecture changes.

- Preserve the token hierarchy and existing Orca-derived visual language.
- Keep primitive behavior in the existing shadcn/Radix wrappers.
- Apply composition guidance to presentation and interaction state; keep domain truth in the engine.
- Treat performance suggestions as hypotheses until a relevant workload demonstrates benefit.
- Do not apply browser URL-state conventions, generic optimistic updates or external loading timings without checking Sphyrna's native behavior and state semantics.

The [Web Interface Guidelines](https://vercel.com/design/guidelines) offer concrete checks for keyboard operation, focus visibility and restoration, usable hit targets, input behavior and feedback. Their web-specific recommendations need this project filter.

## Visual design and interaction

The [Geist Design System](https://vercel.com/geist/introduction) provides references for developer-tool surfaces such as command menus, empty states, errors, file paths and status indicators. Sphyrna already uses Geist Sans and has an established token system. The potential value is comparing individual interaction patterns, not introducing a parallel visual system.

| Area | Relevant Sphyrna surface | Useful assessment |
| --- | --- | --- |
| Information hierarchy | Session list, timeline, dock and composer | Check that ongoing work and pending Requests remain easy to distinguish without competing chrome. |
| Keyboard and focus | Model/effort picker, menus, search and Request cards | Verify complete keyboard paths, initial focus, focus return and unobscured focus rings. |
| Action hierarchy | Send, Stop, retry and approval choices | Match emphasis and disabled states to actual engine state and consequences. |
| Recovery | Provider setup, connection errors and storage errors | Preserve actionable inline errors, useful retry paths and truthful wording. |
| Density and resizing | Composer toolbar, sidebar and changes panel | Inspect narrow windows, long paths, overflow controls and wrapping. |
| Themes and native material | Light/dark, transparency and focus | Check contrast over real native surfaces, not only fixture backdrops. |
| Motion | Streaming, disclosure and automatic scrolling | Preserve reduced motion and the reader's control of scrolling. |
| Content | Tool output, Markdown, counts and timestamps | Keep literal content accurate and metadata readable without excessive emphasis. |

These are proposed review targets, not newly established defects. The backlog already records incomplete broader hover/focus inspection, narrow-toolbar work, large-diff virtualization and native-material contrast checks.

## Components and streaming rendering

### Streamdown

[Streamdown](https://github.com/vercel/streamdown/blob/main/packages/streamdown/README.md) is a standalone React Markdown renderer designed for incomplete streaming content. Its documentation describes unfinished-block handling, memoized rendering, custom components and optional extensions. The [product documentation](https://streamdown.ai/) also describes code highlighting, link/image hardening and independently selectable plugins.

It is the strongest runtime candidate because Sphyrna currently combines react-markdown, GFM, custom file references, custom code blocks, paced text and word fades. Any replacement must preserve those behaviors and the chat token family. Compatibility is not established by the upstream description of a drop-in replacement.

Proposed bounded comparison:

1. Compare the existing renderer with Streamdown using identical fixed streaming sequences, including unfinished code fences, tables and links.
2. Check literal code, final text, copying and file-at-line references.
3. Check light/dark and full/reduced motion without duplicate pacing or animation.
4. Measure rendering cost, composer responsiveness and production bundle impact.
5. Verify the candidate in the actual Tauri WebKit view.

Keep optional math, diagrams and code plugins out of the initial comparison unless an agreed requirement needs them. Syntax highlighting is already a backlog item; it requires a separate size and loading assessment. No performance or size improvement has been measured.

### AI Elements and shadcn patterns

The [legacy AI Elements site](https://elements.ai-sdk.dev/) announces deprecation at the end of November 2026 and a move to shadcn/ui. The [current shadcn AI Elements documentation](https://ui.shadcn.com/docs/ai-elements) presents source-owned compositions for chat, tools, reasoning, plans, confirmations and related agent surfaces.

These are useful comparison inputs for existing composites. They must map to Sphyrna's view types and Request lifecycle; an upstream confirmation or chat state must not define provider approval semantics. Inspect any copied pattern's actual imports before assuming it is independent of AI SDK types or hooks.

Preserve the established fixture, sample and view-type structure. Record copied or adapted implementation material in THIRD_PARTY_NOTICES.md when it is introduced.

## SDKs and architecture

| Candidate | What upstream provides | Fit judgment for Sphyrna |
| --- | --- | --- |
| [AI SDK](https://vercel.com/docs/ai-sdk) | Model/tool APIs, streaming and agent/UI facilities. | No identified need to add a second orchestration layer alongside the Rust engine and provider adapters. |
| [AI SDK UI transport](https://ai-sdk.dev/docs/ai-sdk-ui/transport) | Customizable chat transport. | A Tauri adaptation is technically possible, but adds translation and lifecycle integration work without an established benefit. |
| [SWR](https://vercel.com/oss/swr) | Client data fetching with caching and background revalidation. | No established need for another cache around the current engine snapshot/subscription path. |
| [Workflow SDK](https://workflow-sdk.dev/) | Durable and resumable asynchronous JavaScript/TypeScript execution. | Does not supply a reason to replace the agreed Rust/SQLite Session lifecycle. |
| [json-render](https://github.com/vercel-labs/json-render) | Generated interfaces constrained to a predefined component/action catalog. | Existing screens are deterministic views of contracts. Dynamic model-authored interfaces would be new product scope. |
| [v0 SDK/API](https://v0.app/docs/api/v1) | Programmatic code generation, projects, chats and deployment. | Potential development service for design exploration; no current product-runtime requirement. |

The governing boundary remains Rust contracts, generated TypeScript, feature mappings, view types and presentation composites. A new UI library must fit that boundary. It must not become the source of Session identity, Request status, command receipts or provider lifecycle truth.

React guidance can help isolate expensive timeline rendering from draft input and unrelated screen updates. The selected Session screen currently receives snapshots and updates a clock while work is active. This suggests useful profiling targets; it does not by itself demonstrate a performance defect.

Next.js/RSC/server caching and React Native guidance do not directly match the current deployment target. Turborepo could be reconsidered if build orchestration becomes a demonstrated problem; no such gain was established here. These tools and related skills are listed in Vercel's [official skills catalog](https://vercel.com/docs/agent-resources/skills).

## Plugins and design generation

The [shadcn MCP server](https://ui.shadcn.com/docs/registry/mcp) helps development assistants discover and consume compatible component registries. This fits the existing primitive workflow. A custom Sphyrna registry would add maintenance and distribution work that the current single-app setup does not require.

[v0 MCP](https://v0.app/docs/api/v1/adapters/mcp-server) exposes v0 chats, generation, source editing and preview/deployment operations to MCP clients. It is distinct from connecting an MCP server inside a v0 generation session. For Sphyrna, its possible role is assisting development with alternative designs.

A useful v0 trial would provide a bounded surface, existing tokens, sibling components, English UI copy and explicit React/Vite constraints. Generated output would still require normal source review, fixtures and native verification. Hosted generation may involve account usage and sending selected project material to the service; pricing and account-specific limits were not assessed.

The [Vercel coding-agent plugin](https://vercel.com/docs/agent-resources/vercel-plugin) bundles broad ecosystem guidance, hooks and deployment-oriented commands. Its scope exceeds the current frontend need. Its documented telemetry defaults also deserve review before adoption; the documentation provides an opt-out.

The connected plugin directory returned an available, uninstalled Vercel plugin. That listing confirms availability, not the precise installed toolset or equivalence to the coding-agent plugin above. No connection, authentication or installation was attempted.

## Verification tooling

[agent-browser](https://github.com/vercel-labs/agent-browser) offers browser control, accessibility-tree snapshots and screenshots. It could assist fixture inspection and interaction exploration. A browser session does not establish that the production Tauri webview, IPC and engine path work.

[before-and-after](https://github.com/vercel-labs/before-and-after) currently formats existing screenshots and recordings into a GitHub PR description. It is presentation support for review evidence, not a visual regression engine or native acceptance runner.

Continue using fixtures for appearance and the real native application for user-flow acceptance, as required by [testing.md](../testing.md). Browser inspection must not silently substitute for unavailable native evidence.

## Proposed adoption order

| Order | Proposed action | Completion evidence |
| --- | --- | --- |
| 1 | Apply Web Design Guidelines to one agreed screen flow. | Prioritized, file-linked findings plus observed keyboard/focus and theme evidence. |
| 2 | Evaluate shadcn and composition skills against current project rules. | Reviewed skill contents and explicit project-specific exclusions; no unsolicited bulk refactor. |
| 3 | Profile a representative streaming timeline using selected React guidance. | Reproducible workload and measurements identifying whether a change is warranted. |
| 4 | Run the bounded Streamdown comparison. | Preserved rendering behavior, native observations and measured bundle/render cost. |
| 5 | Compare individual current AI Elements patterns where a real surface needs improvement. | View-type compatibility, token compliance and fixtures for meaningful states. |
| 6 | Try v0 only when alternative visual proposals are useful. | Reviewable component-level proposals that fit the existing design and architecture. |

These actions remain recommendations. This report does not change roadmap scope, settle a new architecture decision or authorize dependency installation.

## Validation and limits

Official web documentation and selected repository source were inspected. No packages, skills or plugins were installed; no application code was changed. No build, native acceptance, browser interaction or benchmark ran for this assessment. Source-level suitability is established only to the extent described above; runtime compatibility, actual performance, account costs and end-to-end visual behavior remain to be evaluated in an authorized trial.
