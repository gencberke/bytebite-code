# Visual replies

Status: agreed

The owner asked on December 22 to improve explanation while avoiding unnecessary visuals and provider work. Use constrained local HTML, including views, disclosures, charts and calculations. No browser download. See [GEN-357](https://linear.app/gencberke/issue/GEN-357) and the [chat design](../design/surfaces.md).

## Purpose

An ordinary answer stays ordinary. The agent should use a diagram when relationships are hard to follow, a formula for math, or a small interactive view when changing a value or switching views teaches something. Prefer prose and tables when equally clear. Do not repeat the display in prose. An explicit request for source code stays source code.

## Behavior

The assistant's Markdown is the saved version and the whole-reply copy source. Normal HTML fences are code. A settled assistant answer can show Mermaid, math and a limited HTML fragment in a dedicated `visual` fence. The user can inspect the source and expand a view. Viewing and manipulating a result are local operations. A reader can quote part of a reply into the current draft and edit it before sending. No automatic follow-up, no additional workspace read, and no mutable provider-side record.

### Supported formats

- Use a `mermaid` fence for a relationship or process. Click the diagram to see it at full size. A `math` or `latex` fence contains one display expression. Dollar signs in prose keep their ordinary Markdown meaning.
- A `visual` fence accepts plain text, small headings, paragraphs, lists, emphasis, code, `details` with `summary`, and top-level `section data-tab="…"` views. Shared content appears above the tabs. Use labeled `input type="range"` controls, `output` for a number and `meter` for a bar. A `data-expr` can combine slider names, decimal numbers, parentheses, unary minus, +, -, *, /, and binary min or max. Undefined results display a dash. For example, when varying pool capacity helps the user understand queue growth, the body of one fence could be

  ```html
  <label>Connections<input type="range" name="pool" min="1" max="12" value="5"></label>
  <section data-tab="Capacity">
    <meter aria-label="Requests per second" max="30" data-expr="pool / 0.4"></meter>
    <p>Queue growth: <output data-expr="max(0,18-pool/0.4)"></output> requests/s</p>
  </section>
  <section data-tab="Assumptions">18 arrivals/s. Each query holds a connection for 400 ms.</section>
  ```

- [Linked pages](#linked-pages) show a complete HTML document from the workspace.
- Inputs, disclosure state and the selected tab stay local across source inspection and expansion. Reset restores the supplied numbers. Reopening history starts from saved source. The agent never learns changes through the view.
- In a settled table, copy normalized Markdown with link destinations or CSV with labels and spreadsheet formula protection. In the expanded view, sort by a column, copy the current order or reset it. The inline table stays in the author's order. Expanding uses only cached workspace thumbnails.
- Select a passage within one completed reply to quote it. Tab, then Enter, or click Ask in chat. Open an editor at the selection, keep the passage marked in the reply and optionally write a comment. The field grows with its text. Enter or Add to draft saves the passage and comment as a separate item above the message. Shift+Enter adds a line, and Cancel or Escape discards only the open edit.
- Keep saved quotes per Session across navigation and reload. Allow repeated passages, editing each comment and removing individual items without changing the message text. Preserve the selected words. Send, Queue and Steer format each passage as a Markdown blockquote followed by its comment in draft order, before any diff comments. After queuing, the combined message is editable as text. Editing an earlier message, a cross-message selection and read-only Sessions do not offer that action.

### Linked pages

A paragraph in a settled reply that contains only a link to a workspace `.html`
or `.htm` file shows that page live in the reply, without a click. The link and
**Expand** show it over the window. **Open source** uses the reader's
[file destination](workspace-files.md#file-links-in-the-conversation). Links
inside a sentence, with a line number or to a website are unchanged.

Expanding and closing keep the same running page, with whatever the reader did
in it. Escape closes the larger view, also from inside the page unless the page
uses the key itself. Inline JavaScript and CSS work, as do `data:` images and
fonts. The page has a fixed height in the reply and scrolls inside it, so
loading never moves the text around it. A table keeps the room of its actions
while it is written, so the end of a reply moves nothing either.

The owner's condition is that this stays cheap in performance, resource use
and model quota ([D-92](../decisions.md#d-92-run-linked-html-pages-in-the-reply)).
A page is read once, through the confined workspace reader, when it comes within
one screen of view. Further away it is removed with everything it was running,
and returning reads the current file and starts it again. No provider request is
involved and the page is not kept in history. A missing file, one over the
reader's 1 MiB or 20,000 line limit and any other failure are named on the card
with **Retry**.

The agent is told once, in its introduction, to link a self-contained page
alone in a paragraph and to say when the chat cannot show something.

### Linked audio

A paragraph in a settled reply that contains only a link to a workspace `.mp3`,
`.wav` or `.m4a` file shows a player: Play or Pause, a position slider, the
time and the volume. The file name stands above it; the link's words stay for Find and
screen readers. Every player shares one volume, kept for the next start, and
the speaker mutes it. The volume slider opens beside the speaker on hover or
keyboard focus and stays open on touch devices. Symbols such as an emoji and the
file's own path in code may stand beside the link. Links inside a sentence or a list,
and files outside the workspace, are unchanged or fail on the card.

Nothing is read before the first Play, so the length appears then. The host
sends at most 1 MiB per request through the confined workspace reader, and
seeking asks only for the part it needs. The first keyboard step seeks immediately.
While more steps arrive, the thumb follows the keys and playback seeks once to the
last position after a short pause. Pointer drags seek on release.
Starting one recording pauses the
other. Playback stops when its reply leaves the window's history or the reader
opens another Session. A file that cannot be read or decoded is named on the
card, and Play tries again. Replacing a recording in place takes effect on
retry or on replay after it finishes. There is no waveform, since drawing
one decodes the whole file.

## Invariants and failures

A linked page runs in a frame with an opaque origin and its own content policy.
It must not reach app commands, the app's document or storage, other files, the
network, popups or the main window's address. The bundled app admits frames only from
the preview origin. Each read is served once under a random address and never
cached. The host does not deliver a page unless it has verified isolation.

On **macOS**, the app uses `page-preview:`. The host disables WebRTC, DNS
prefetching and link preconnecting in WebKit and checks all three settings.
The Vite development interface lacks the bundled frame policy, so a page can
still move its own frame to a website there.

On **Windows**, the app uses `http://page-preview.guard.localhost`, served
in memory outside Tauri's trusted application origins. Only the top document
gets Wry IPC and Tauri's main-frame scripts. The host limits top navigation
to the app. Pages receive `Connection-Allowlist: ()` and
`X-DNS-Prefetch-Control: off` in addition to the sandbox and content policy.

Before mounting the Windows chat, two fixed sandboxed documents try an
in-memory request. The control must reach the host, the restricted request
must fail without reaching it, and neither frame may expose the app bridge.
A failure or frame timeout keeps ordinary file links, the host rejects preview
reads and the agent receives no page instruction. Linux retains file links.

A page shares the webview's thread, so one that never yields freezes the window.
The app notes a page before it runs and clears the note once the window still
answers a second later. A page still noted at the next start does not run until
the reader chooses **Run**, so a restart always recovers.

The rest of this section covers fences in the reply. Never execute their code, follow links or use the network to render a visual. Parse a bounded fragment as data and construct only known elements with application-controlled attributes. Preserve source if a renderer is unavailable, over budget or cannot interpret its input. User messages, file previews, plans and tool logs do not create active visual replies. Preserve the [history and streaming contract](paged-history-contract.md).

Only enhance eligible final replies near the viewport. During streaming, partial history loads and Find reveals, keep the source readable. Cap syntax highlighting at 32,000 characters and keep the block plain if a line exceeds 2,000 characters or the highlighter returns over 3,000 spans. Limit each diagram to 12,000 characters, 160 edges and a 512,000 output budget. Limit formulas to 4,096 characters and disable custom definitions and trusted commands. A visual has at most 16,384 source characters, 384 parsed nodes, 12 levels, 12 sliders and 8 tabs. Each expression allows 240 characters and 64 tokens.

## Library evaluation

The versioned [dependencies](../architecture.md#libraries-for-generic-interface-work) provide maintained parsers and a sanitizer through their public APIs. Update the diagram renderer and SVG filter together and repeat the hostile-input check. Pele's on-demand diagram families and CSS variables fit the webview. DOMPurify strips active SVG elements before insertion, followed by a local-reference check. KaTeX uses native MathML without web fonts. parse5 constructs a detached tree without a DOM or resource fetch. Only the app constructs elements from its allowlist. None owns React state, history or a provider lifetime. In native macOS WebKit the queue example rendered from a saved reply and the script/image example stayed source. Unsupported syntax stays readable. No browser download or document server is required.

The owner approved highlight.js for chat. A cold TypeScript example stopped
partway through a line with the file viewer's Shiki engine, even at its
default 500 ms line budget in WebKit. A worker trial duplicated grammar
assets and produced no colors in the native window. The existing WebAssembly
alternative was blocked by the webview policy. Keep the policy intact.
Load highlight.js core and one explicitly selected grammar. Filter spans,
verify source text equality, and pass only text and known syntax colors to
React. Unknown languages remain plain code. Keep this dependency and its
grammar allowlist under the same upgrade checks as the diagram renderer.

The December 22 production comparison used the same clean source layout,
Vite 8.3.7 and `vite build --manifest` for baseline `9e388964` and the
GEN-357 changes. Traverse static imports and CSS from `index.html`, count
each asset once, and gzip each at level 6. Exclude fixtures and dynamic
imports from startup. These are assets, not latency or memory measurements.

| What loads | Bytes | Gzip bytes |
| --- | ---: | ---: |
| Startup before | 1,599,117 | 527,657 |
| Startup after | 1,611,171 | 532,303 |
| Added at startup | 12,054 | 4,646 |
| First highlighted TypeScript fence including the shared sanitizer | 60,788 | 23,894 |
| Interactive view and HTML parser | 157,578 | 44,138 |
| Formula and renderer | 259,376 | 76,841 |
| Diagram entry including the shared sanitizer, before the requested family | 57,378 | 22,854 |

The same sanitizer chunk (29,023 bytes) is reused. highlight.js core and all
24 supported grammars together add 119,676 deferred bytes. All diagram
families and their shared modules total 717,004 deferred bytes. The complete
output grew by 1,270,702 bytes excluding the manifest. The webview reported
no module resource timings, so use the production graph for byte counts and
viewport tests for timing of activation.

## Reference

T3 Code at `469edb64a7` (ahead of the historical inventory pin) documents the distinction between visual replies and MCP Apps in `docs/user/html-renders.md`. Its `apps/server/src/mcp/toolkits/html/{tools,handlers}.ts` preview and publish executable documents. `packages/provider-core/src/server/orchestrationInstructions.ts` teaches the agent when to use them. ByteBite uses one message for the owner's restricted subset and avoids a mandatory preview request, browser or asset server. The source toggle, on-demand diagram rendering, table copy and selected-passage comments follow `apps/web/src/components/chat/{MarkdownMermaidCodeBlock,MermaidDiagram,MarkdownTable,AssistantCitationCommentEditor}.tsx`.

## Acceptance

Exercise a streamed reply, re-open the saved result, use a control, copy the original and quote into an existing draft. Verify no new provider turn. Test plain HTML and malformed and hostile fragments, and compare ordinary answer rendering and bundle size.

For linked pages run `pnpm test:native --ui-parity --case html-page`. It checks
that a page runs in view, keeps its state when expanded, stops once far away and
runs again on return, and tests forbidden routes against local TCP and UDP
listeners. On Windows a peer can start while its packets remain blocked.
Check the DNS control and the unavailable path using the
[native guide](../testing-native.md#windows-linked-pages). Repeat after
Tauri, Wry or webview upgrades.

For linked audio run `pnpm test:native --ui-parity --case linked-audio`. It
checks that nothing is read before Play, that a long recording seeks without
reading everything between, and that a missing file is named. The recording is
silent.
