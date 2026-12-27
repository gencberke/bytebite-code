# Native Rust desktop feasibility

Preliminary research, 2026-12-28 · [GEN-410](https://linear.app/gencberke/issue/GEN-410) · [Comparison plan](../plans/native-rust-desktop.md)

**Recommendation.** Test GPUI with the existing Rust engine. The hardest
question is whether a live HTML page can scroll inside a native conversation
without covering controls or gaining access to the app. Test that early.
No ByteBite native prototype, measured speedup or reliability result exists
in this study.

## What the current client owns

Source snapshot `71f43b73a2a276f50c2251c293bd8462dfcac6c4`. This identifies
the research input only. The release reference needs separate verification.

| Application entry | Reachable TS/TSX files | Source lines |
| --- | ---: | ---: |
| Desktop | 585 | 83,887 |
| Remote web | 548 | 79,587 |
| Shared by both | 531 | 76,839 |

Method: bundle [desktop](../../apps/desktop/src/app/main.tsx) and
[Remote](../../apps/remote/src/main.tsx) separately in memory with esbuild
0.28.2, their respective tsconfigs, ESM output and external packages and
assets. Intersect metafile input paths for local TS/TSX excluding generated
contracts. Count whole files including comments and blank lines. The 90.8%
overlap by desktop file count measures shared dependencies. It predicts
neither rewrite effort nor the share of behavior available on a phone.

- **Reusable core.** No Tauri dependency appeared in the 17 crate manifests
  under `crates/`. Keep the engine, provider adapters, contracts, durable
  history, queue and Remote protocol behind the [existing boundaries](../architecture.md#invariants-to-preserve).
  The host has 81 Tauri command annotations across platform configurations.
  Reconnect [startup and shutdown](../../apps/desktop/src-tauri/src/main.rs),
  updates, notifications, window controls, clipboard and file dialogs.
- **Client behavior.** [SessionController](../../apps/desktop/src/app/session-controller.ts)
  and the [connection](../../apps/desktop/src/real-source/engine-connection.ts)
  manage selection, paging, event order and resynchronization. Direct Rust
  calls can remove local serialization. They still need bounded delivery,
  cancellation and a distinction between command receipt and completion.
- **Upgrade risk.** [Draft storage](../../apps/desktop/src/app/composer-draft-storage.ts)
  includes skills, comments and unconfirmed send identities in WebView
  storage. SQLite alone cannot restore these. Losing an identity can turn
  a delivery check into a second paid Turn.
- **Remote.** The [web app](../../apps/remote/src/remote.tsx) imports the desktop
  workspace. Its [transport](../../apps/remote/transport/Cargo.toml) already
  uses Rust/WASM. Keeping the current browser client protects access but
  creates two UIs to maintain. Check touch, keyboard, push, device storage,
  grant revocation and reconnect before choosing shared WASM views.

## What upstream evidence supports

Read-only observations at the linked revisions. No upstream code was copied,
built or adopted.

| Candidate | Evidence and limitation |
| --- | --- |
| [GPUI](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/README.md) | Native macOS, Windows and Linux plus WASM. Pre-1.0 APIs can change. [AccessKit support](https://gpui.rs/docs/app/accessibility/) still requires focus, keyboard and screen reader checks. |
| [GPUI Kit](https://github.com/longbridge/gpui-kit/tree/f7dce873252bae9074ea25b603eee92195c049e1) | Lists, text, docking and code views are promising. Its [web guide](https://github.com/longbridge/gpui-kit/blob/f7dce873252bae9074ea25b603eee92195c049e1/website/docs/webassembly.md) treats full application delivery as unproven. |
| [Aether](https://github.com/PrashnaLabs/aether/blob/153b6b6429a6d78e9cdb64143d59d02b2c32b435/Cargo.toml) | A similar agent desktop uses GPUI Kit 0.7.3 and alacritty_terminal 0.26. This establishes precedent only. Retain our terminal permissions, selection and disconnect behavior. |
| [Tauri with Leptos](https://v2.tauri.app/start/frontend/leptos/) and [Iced](https://github.com/iced-rs/iced) | Leptos can move UI logic to Rust while retaining the main WebView. Iced offers native rendering. GPUI has the closer agent and editor examples for the first trial. |

**Live pages.** The [GPUI WebView integration](https://github.com/longbridge/gpui-kit/blob/f7dce873252bae9074ea25b603eee92195c049e1/crates/webview/README.md)
reports clipping limitations, conditional macOS overlay support, Windows
overlays covered by the page and no native Wayland embedding. Preserve the
[current isolation checks](../specs/visual-replies.md#invariants-and-failures)
and [Windows Wry safeguards](../architecture.md#windows-page-isolation).
Linux currently keeps file links. An external window would change the interaction.
[WebKit can cache processes](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/WebProcessCache.cpp)
after a preview closes.

**Documents and drawing.** [PDF.js](../../apps/desktop/src/components/files-panel/pdf-pages.ts)
provides range reads and selectable text. [Silurus](https://ooxml.silurus.dev/)
uses Rust/WASM and browser Canvas. Parsing alone cannot reproduce pagination,
zoom or worksheet navigation. Test these before expanding the web exception.
Retain scene definitions and compare [WebGL drawing](../../apps/desktop/src/components/brand/scene-renderer.ts),
text metrics, motion and GPU use. Validate diagram, formula and diff selection
against saved examples.

**Why measure.** In one [sidebar run](../plans/resource-stability.md#sidebar-controls-2026-12-26)
on `d119916d`, WebContent accounted for 549 MiB at a 637 MiB app peak.
The [earlier optimization results](../platforms.md#macos-performance-baseline-2026-12-25)
also show gains within the current stack. Native drawing still needs memory
for text, images and GPU surfaces. A shared process can expose the engine to
a fatal UI crash. Neither result establishes the beta baseline or a gain.
