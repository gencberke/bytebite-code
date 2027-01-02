# Third-party notices

ByteBite Code contains material derived from the projects below, and ships the Geist typeface. The packaged app carries this file in its resources. Keep this file current whenever code, styles or documents are copied or adapted from another project.

## Wry

- Source: [Wry 0.57.2](https://crates.io/crates/wry/0.57.2), MIT license.
- `vendor/wry` contains the library source with the Windows main-frame and IPC guards in `src/webview2/mod.rs` and URL scheme handler lifetime fixes in `src/wkwebview/` for Apple platforms. The manifest omits example targets.

```
MIT License

Copyright (c) 2020-2023 Ngo Iok Ui & Tauri Programme within The Commons Conservancy

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## GPUI

- Source: [gpui 0.3.0](https://crates.io/crates/gpui/0.3.0), Copyright 2022 - 2025 Zed Industries, Inc., Apache License 2.0.
- `vendor/gpui` is the published crate with its license, [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0). We changed `src/scene.rs`, `src/window.rs`, `src/window/a11y.rs` and `src/window/a11y/debug.rs` and added `src/scene/backdrop.rs`, `src/scene/live_layer.rs`, `src/window/live_layer.rs` and `src/window/a11y/replay.rs`. `vendor/gpui-live-layer.patch` holds every change.
- Source: [gpui_platform_apple 0.3.0](https://crates.io/crates/gpui_platform_apple/0.3.0), Copyright 2022 - 2025 Zed Industries, Inc., Apache License 2.0.
- `vendor/gpui_platform_apple` is the published crate with its license, [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0). We changed `src/metal_renderer.rs` and `src/shaders.metal` to clear a frame to its backdrop, reuse path scratch buffers and omit the depth prepass on translucent frames, and to count waits for a drawable in test builds. `vendor/gpui-platform-apple.patch` holds every change.
- Source: [gpui_platform_windows 0.3.0](https://crates.io/crates/gpui_platform_windows/0.3.0) and [gpui_platform_linux 0.3.0](https://crates.io/crates/gpui_platform_linux/0.3.0), Copyright 2022 - 2025 Zed Industries, Inc., Apache License 2.0.
- `vendor/gpui_platform_windows` and `vendor/gpui_platform_linux` are the published crates with their license, [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0). We changed them to ask for a frame only when a window wants one: `src/direct_manipulation.rs`, `src/events.rs`, `src/gpui_platform_windows.rs`, `src/platform.rs`, `src/window.rs` and the new `src/frame_clock.rs` for Windows, and `src/linux/x11.rs`, `src/linux/x11/client.rs`, `src/linux/x11/window.rs` and the new `src/linux/x11/frame_pace.rs` for Linux. `vendor/gpui-platform-windows.patch` and `vendor/gpui-platform-linux.patch` hold every change.
- Source: [gpui-base 1.1.0](https://crates.io/crates/gpui-base/1.1.0), Apache License 2.0.
- `vendor/gpui_base` is the published crate with its license, [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0). We changed `src/text/document.rs`, `src/text/node.rs` and `src/text/style.rs` to space the blocks of a reply, draw its bullets and head its code blocks as our web chat does. `vendor/gpui-base-text.patch` holds every change.

## Orca

- Source: https://github.com/stablyai/orca at `668089d638c0b72ddf43384696438f61b3b72193`
- License: MIT, Copyright (c) 2026 Lovecast Inc.
- Used in:
  - `apps/desktop/src/styles/main.css` (design tokens, adapted from `src/renderer/src/assets/main.css`)
  - `docs/design/STYLEGUIDE.md` (adapted from `docs/STYLEGUIDE.md`)
  - `docs/design/orca-reference/` (unmodified copies of `docs/STYLEGUIDE.md` and `docs/styleguide/*.md`)
  - `apps/desktop/src/components/session-list/`, `apps/desktop/src/components/session-timeline/`, `apps/desktop/src/components/session-requests/`, `apps/desktop/src/components/composer/`, `apps/desktop/src/components/session-view/`, `apps/desktop/src/components/app-shell/`, `apps/desktop/src/components/new-session/`, `apps/desktop/src/components/changes-panel/`, `apps/desktop/src/components/settings/`, `apps/desktop/src/components/status-bar/` and `apps/desktop/src/components/session-search/`. The layout, utility classes and states are adapted from `src/renderer/src/components/activity/`, `src/renderer/src/components/native-chat/`, `src/renderer/src/components/app-shell/`, `src/renderer/src/components/agent/`, `src/renderer/src/components/new-workspace/`, `src/renderer/src/components/status-bar/` (the Keep computer awake menu and its descriptions follow `CaffeinateStatusSegment.tsx`) and `src/renderer/src/components/worktree-jump/` (the session search palette). The composer's `/` menu follows `native-chat/composer/pickers/NativeChatAutocompleteMenus.tsx`. The code is new.

```
MIT License

Copyright (c) 2026 Lovecast Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Geist typeface

- Source: https://github.com/vercel/geist-font through the `@fontsource/geist` package 5.3.0
- License: SIL Open Font License 1.1, Copyright 2024 The Geist Project Authors
- Used in: `apps/desktop/src/app/fonts.ts` loads weights 400, 500 and 600; the font files are bundled unmodified with the app's page.

```
Copyright 2024 The Geist Project Authors (https://github.com/vercel/geist-font) Geist-Italic[wght].ttf: Copyright 2024 The Geist Project Authors (https://github.com/vercel/geist-font)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

## T3 Code

- GEN-380 follows the environment selection, pairing, connection recovery and terminal behavior studied in the [Remote access findings](docs/reference/remote-access-findings.md). ByteBite implements its own host, gateway and controllers.
- Source: https://github.com/pingdotgg/t3code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
- License: MIT, Copyright (c) 2026 T3 Tools Inc.
- Used as a behavioral reference for the engine, including the independently written lifecycle and testing descriptions in `docs/specs/walking-skeleton.md`, `docs/specs/first-codex-turn.md`, `docs/reference/codex-first-provider-findings.md` and `docs/testing.md`. These behavioral documents are independently written; the A3 rendering adaptation is listed separately below.
- GEN-362 follows the gallery wrapping and pointer zoom interactions in T3 Code's `apps/web/src/components/chat/ExpandedImageDialog.tsx` and `ZoomableImage.tsx` at `469edb64a7`. The desktop implementation uses its own thumbnail registry and bounded CSS transforms.
- GEN-79 follows the transcript filtering, message retention and duplicate rules in `apps/server/src/project/AgentSessionScanner.ts` for the Rust Codex and Claude readers.
- GEN-50 adapts selected diff hunk formatting and Markdown fence sizing from `apps/web/src/reviewCommentContext.ts` in `apps/desktop/src/components/session-timeline/diff-comment-selection.ts` and `apps/desktop/src/app/review-comments.ts`. The gutter interaction follows `apps/web/src/components/diffs/AnnotatableCodeView.tsx`.
- Composer file mentions follow the link format from `packages/shared/src/composerTrigger.ts` in `apps/desktop/src/components/composer/file-mentions.ts`.
- History paging was also investigated for the independently written `docs/reference/t3code-history-paging-findings.md`, `docs/specs/paged-history.md` and `docs/paged-history-contract.md`; no source or document text was copied, and T3's transport/service layout and oversized-row exception are not adopted.
- Queue decision separation was investigated for GEN-60 in `docs/reference/journey-j04-work-control-findings.md`. The input-only policy examples and plan/commit/effect separation informed the independently written `bytebite-code-queue` boundary; no T3 implementation or document text was copied, and its event log/outbox and queue exceptions are not adopted.
- The managed workspace naming convention in `crates/bytebite-code-engine/src/managed_workspace.rs` follows `apps/server/src/project/ManagedProjectFolders.ts`. The Rust implementation is independently written.
- MCP approvals follow `apps/server/src/provider/CodexMcpElicitation.ts` and the
  elicitation handlers in `CodexAdapterV2.ts` and `ClaudeAdapterV2.ts`. The Rust
  adapters independently implement form consent and protocol-native declines.
  Permanent grants are outside M1.
- MCP tool and web search projection in `crates/bytebite-code-codex/src/tool_activity.rs` follows the item lifecycle and selection of presented fields in `apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts` and `packages/shared/src/toolOutput.ts`. The Rust projection is independently written for bounded textual display.
- Provider update ownership, release caching and post-update verification follow the behavior in `packages/provider-core/src/server/{maintenanceResolver,ProviderLatestVersions}.ts` and `apps/server/src/provider/providerMaintenanceRunner.ts`. Claude Code update channel precedence follows `apps/server/src/provider/Drivers/ClaudeMaintenance.ts`. ByteBite Code independently resolves the local installation and checks its package manager or vendor release metadata.
- Provider compatibility follows T3 Code's version-range behavior in
  `apps/server/src/provider/providerCompatibility.ts`. ByteBite Code defines its own
  compatibility floors and known-broken releases under D-54.
- Claude prompt result correlation, outcome classification and reply recovery, and Codex metadata-only resume follow `ClaudeAdapterV2.ts` and `CodexAdapterV2.ts` at the pinned revision. ByteBite Code independently implements the rules in its Rust protocol adapters.
- The Antigravity adapter in `crates/bytebite-code-antigravity/` follows `apps/server/src/provider/acp/AntigravityProtocol.ts`, `AntigravityAcpSupport.ts` and `packages/provider-acp/src/server/adapter.ts` at the pinned revision for: questions arriving as permission requests whose tool call id starts with `interaction_`, Full access staying in the native `default` mode with the adapter answering allow once, the fields a command is read from, and prompt usage counted in Gemini's way. The ACP client in `crates/bytebite-code-acp/` and the adapter are independently written in Rust; no T3 source is copied.
- Local request history for Antigravity and OpenCode in the adapters' `usage_history.rs` files follows the metadata fields, fork boundaries and free-model rules studied in T3 Code `ef11ba5684ef87731553eea621c8381b56141d07` (newer than the project pin), `apps/server/src/provider/Drivers/antigravityUsageReader.ts` and `packages/provider-opencode/src/server/usage.ts`. The Rust implementations are independent.
- Antigravity and OpenCode plan usage limits in `crates/bytebite-code-antigravity/src/usage_limits.rs` and `crates/bytebite-code-opencode/src/usage_limits.rs` follow `apps/server/src/provider/antigravityUsageLimits.ts` and `packages/provider-opencode/src/server/usageLimits.ts` at the pinned revision for what a window means: the window kinds and lengths, an untouched Antigravity window naming no reset, and the OpenCode Go window ids. The Rust readers are independently written and ask each CLI's own usage command; T3's credential reading and web requests are not adopted.
- The latest-Turn sidebar preview uses the attention precedence of the
  T3 Code sidebar. ByteBite Code combines it with the owner's approved second line
  and its own durable preview projection. The Codex command approval uses
  the comparable T3 Code choices and the wording approved in GEN-139.
- Checkpoint storage/rollback, scratch promotion and separate title generation informed the independently written M1 planning follow-up in `docs/reference/engine-reuse-findings.md` and `docs/archive/mock-first-m1-run.md`; no source or document text was copied.

- `apps/desktop/src/assets/provider-marks/opencode.svg` is OpenCode's mark from `apps/marketing/public/harnesses/opencode-dark.svg` at the pinned revision (GEN-302), drawn in one color as the other provider marks are: the shapes are unchanged, the frame takes the text color and the inner block, a darker tone in the source, 30% of it; the viewBox is squared and the size, mask and clip attributes were removed. The mark itself is a trademark of OpenCode's makers. It is used only to name the provider in ByteBite Code.

- Bounded provider stderr and the end-of-stream drain budget in `crates/bytebite-code-runtime/src/stderr_tail.rs` follow the policy in `packages/effect-codex-app-server/src/_internal/stdio.ts`. The Rust implementation and launcher transport are independently written.

## Visual Studio Code launcher and npm command shims

- Source: [microsoft/vscode](https://github.com/microsoft/vscode) `resources/win32/bin/code.cmd`, MIT, Copyright (c) Microsoft Corporation; and the `.cmd` shims npm's [cmd-shim](https://github.com/npm/cmd-shim) (ISC) wrote for Claude Code and Codex on a Windows machine.
- Used in: test fixtures only. `crates/bytebite-code-runtime/src/editor.rs` holds the seven-line launcher text and `crates/bytebite-code-runtime/src/executable_search.rs` the shim texts, so that the Windows resolution of an editor and of a provider is tested against what those tools really write. Neither is run or shipped.

## OpenAI Codex protocol

- Source: [openai/codex](https://github.com/openai/codex), installed `codex-cli 0.167.0` stable app-server schema generated on 2026-11-12. Upstream [license](https://github.com/openai/codex/blob/main/LICENSE): Apache-2.0, checked on the same date.
- `crates/bytebite-code-codex/` independently implements the stdio protocol and scripted peer using that schema's field names, enum variants and payload shapes. No upstream implementation or full SDK is copied. Ignored versioned schema snapshots and their hashes remain review evidence under `artifacts/codex/protocol-0.167.0/`.
- The native folder picker uses the standard `tauri-plugin-dialog` dependency (MIT/Apache-2.0), retaining its package licenses; no plugin implementation is copied into ByteBite Code.

- A3 `apps/desktop/src/components/session-timeline/file-change-patch.ts` adapts the visible-row offset compaction from `apps/web/src/lib/diffRendering.ts:132` (`compactPartialHunkOffsets`) at the same pinned T3 revision. It keeps source line coordinates intact while normalizing the public Pierre partial-patch render indices. No T3 runtime, store or local Pierre patch is imported. Its MIT notice follows.

```text
MIT License

Copyright (c) 2026 T3 Tools Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Pierre Diffs

- Dependency: `@pierre/diffs@1.6.4`, Apache-2.0, Copyright 2025 Pierre Computer Company.
- Upstream: [Pierre Diffs](https://diffs.com/); [versioned license](https://unpkg.com/@pierre/diffs@1.6.4/LICENSE.md).
- Used through its public root and React APIs in `apps/desktop/src/components/session-timeline/file-change-diff.tsx` for file-card rendering and local row virtualization. ByteBite Code supplies token styling and a presentation-model adapter; no library fork/internal import or T3 package patch is shipped. The dependency retains its upstream license material.
- The file viewer's `--syntax-*` colors in `apps/desktop/src/styles/main.css` adapt hues from the `pierre-light` and `pierre-dark` themes of `@pierre/theme@2.0.0` (Apache-2.0, Copyright 2025 Pierre Computer Company; a dependency of `@pierre/diffs`), darkened or lightened for contrast on ByteBite Code's editor surface. The scope mapping in `apps/desktop/src/components/files-panel/file-code-view.tsx` is ByteBite Code's own.

## Local document previews

[PDF.js](https://github.com/mozilla/pdf.js) is distributed under Apache-2.0.
The selection styles in `pdf-selection.css` adapt the PDF.js text layer.
[Silurus OOXML](https://github.com/yukiyokotani/office-open-xml-viewer)
is distributed under MIT, copyright © 2026 Yuki Yokotani. The desktop
assets include their licenses under `licenses/`, the OOXML third-party
notices and the license files alongside the PDF fonts, maps and decoders.

[resvg](https://github.com/linebender/resvg) is used under Apache-2.0
and [rust-csv](https://github.com/BurntSushi/rust-csv) under the Unlicense.

## Visual replies

Chat uses the public APIs of the following unmodified packages. The renderers load on demand.

- [Pele 1.8.0](https://unpkg.com/pele@1.8.0/LICENSE), MIT, Copyright (c) 2026 kepano.
- [KaTeX 0.18.10](https://unpkg.com/katex@0.18.10/LICENSE), MIT, Copyright (c) 2013-2020 Khan Academy and other contributors.
- [parse5 8.0.1](https://unpkg.com/parse5@8.0.1/LICENSE), MIT, Copyright (c) 2013-2019 Ivan Nikulin.
- [DOMPurify 3.4.17](https://unpkg.com/dompurify@3.4.17/LICENSE), Apache-2.0 or MPL-2.0, Copyright (c) Cure53 and other contributors.
- [highlight.js 11.13.0](https://unpkg.com/highlight.js@11.13.0/LICENSE) for explicitly named languages in completed replies.

```
BSD 3-Clause License

Copyright (c) 2006, Ivan Sagalaev.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

* Neither the name of the copyright holder nor the names of its
  contributors may be used to endorse or promote products derived from
  this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

The following MIT terms apply to Pele, KaTeX and parse5.

```
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

---

The reset icon of the zoom controls is "rotate-ccw" from Lucide v1.14.0
(https://lucide.dev), under the ISC License:

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

## Apple macOS process interfaces

- `crates/bytebite-code-codex/src/runtime_job.rs` independently declares Rust FFI layouts/constants for process unique identity, resource-coalition membership and audit-token signalling. References checked on 2026-11-12: Apple's [process-info declarations](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/proc_info_private.h), [process-info and signal implementation](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/proc_info.c), [process identity lookup](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/kern_proc.c), [fork inheritance](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/kern_fork.c) and [coalitions](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/coalition.c).
- Those Apple sources carry their Apple copyright notices and [Apple Public Source License 2.0](https://opensource.apple.com/apsl/) terms. No Apple kernel function implementation is copied. The referenced ABI sizes, field offsets and numeric flavors are expressed independently in Rust; fetched reference text and hashes are retained as ignored correction-review evidence.

## shadcn/ui

- Source: https://github.com/shadcn-ui/ui, registry style `new-york-v4`, added with the `shadcn` CLI 4.23.0
- License: MIT, Copyright (c) 2023 shadcn
- Used in:
  - `apps/desktop/src/components/ui/button.tsx` (registry component; import path changed to `@/lib/class-names`, destructive text color changed to the `destructive-foreground` token)
  - `apps/desktop/src/components/ui/command.tsx`, `dialog.tsx`, `dropdown-menu.tsx`, `popover.tsx`, `slider.tsx`, `context-menu.tsx`, `input.tsx`, `checkbox.tsx`, `switch.tsx`, `toggle.tsx`, `toggle-group.tsx` and `tooltip.tsx` (registry components; import path changed to `@/lib/class-names`, shadows changed to `shadow-floating`, the dialog overlay changed to the `background` token, the tooltip arrow radius changed to `rounded-xs`, the tooltip delay set to 600 ms; the slider takes track, range and thumb props and uses the `background` token and `shadow-xs` on its thumb; the input uses `text-sm`; the command input takes a `wrapperClassName`; the checkbox uses `rounded-xs`)
  - `apps/desktop/src/lib/class-names.ts` (the `cn` helper, renamed from `lib/utils.ts`)

```
MIT License

Copyright (c) 2023 shadcn

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Simple Icons

- Source: [Simple Icons 15.11.0](https://github.com/simple-icons/simple-icons/tree/15.11.0/icons)
- License: [CC0 1.0](https://github.com/simple-icons/simple-icons/blob/15.11.0/LICENSE.md)
- The Extensions preview uses `docker.svg`, `linear.svg`, `postgresql.svg`
  and `sentry.svg` under `apps/desktop/src/assets/extension-marks/`.
  Each brand belongs to its respective owner.

## Lobe Icons

- Source: https://github.com/lobehub/lobe-icons, npm package `@lobehub/icons-static-svg` 1.102.0
- License: MIT, Copyright (c) 2023 LobeHub
- Used in:
  - `apps/desktop/src/assets/provider-marks/antigravity.svg`, `antigravity-color.svg`, `claude.svg` and `openai.svg` (from the same names under `icons/`); the `width`, `height` and `style` attributes were removed.
  - Usage uses the blue from `icons/antigravity-color.svg` and the coral from `icons/claude-color.svg` for provider shares.
  - The Extensions preview uses the same-named files under `apps/desktop/src/assets/extension-marks/` for Brave, Cloudflare, Figma, Firecrawl, GitHub, n8n, Notion, Obsidian, Railway and Vercel. Width, height and style attributes were removed. Each brand belongs to its respective owner.
- The marks themselves are trademarks of Google, Anthropic and OpenAI. They are used only to name each provider in ByteBite Code.

```
MIT License

Copyright (c) 2023 LobeHub

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```


## OpenAI Apps SDK UI icons

- Source: https://github.com/openai/apps-sdk-ui, npm package `@openai/apps-sdk-ui` 0.2.2 (`dist/es/components/Icon/svg/`)
- License: MIT, Copyright 2025 OpenAI
- Used in:
  - `apps/desktop/src/components/ui/icons.tsx`: the glyphs of the app's icons, copied from the named icon components. The `Mcp` glyph's fixed dark fill was removed so it takes the text color.

```
Copyright 2025 OpenAI

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```


## Keyline Icons

- Source: https://github.com/keyline-icons/keyline-icons
- License: MIT, Copyright (c) 2026 Keyline Icons
- Used in:
  - `apps/desktop/src/components/session-list/filled-states.ts`, `apps/desktop/src/components/ui/icons.tsx` and `apps/native/assets/icons.rs`: eight filled state marks.

```
MIT License

Copyright (c) 2026 Keyline Icons

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## WebdriverIO and Tauri setup references

- `apps/desktop/src-tauri/` bootstrap/plugin configuration and the native runner setup follow the published [Tauri testing](https://v2.tauri.app/develop/tests/webdriver/) and [WebdriverIO Tauri](https://webdriver.io/docs/desktop-testing/tauri) examples, checked on 2026-11-11. Engine/provider logic and acceptance scenarios are independently written.
- WebdriverIO's `@wdio/tauri-service` and `tauri-plugin-wdio-webdriver` 1.5.1 are MIT licensed, Copyright (c) 2024 WebdriverIO Community. They are test dependencies; the optional embedded server is compiled only for acceptance. Their license text follows.
- Tauri documentation permits MIT or CC-BY reuse; these small setup patterns use the MIT option. Tauri libraries retain their MIT/Apache-2.0 package licenses. The transparent placeholder application icon is generated locally, not copied artwork.

```
MIT License

Copyright (c) 2024 WebdriverIO Community

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```


## SQLite storage dependencies and interfaces

- `crates/bytebite-code-engine/` uses pinned rusqlite 0.41.1 (MIT) and its bundled libsqlite3-sys 0.39.1 / SQLite 3.54.1. Package license material remains with the dependencies; no rusqlite or SQLite implementation is copied into ByteBite Code. Local primary API/source references were checked on 2026-11-12 for transactions, busy timeout, journaling and SQLite's POSIX lock-byte range.
- Lifetime ownership independently calls libc's open-file-description locking API (`F_OFD_SETLK`) using the installed macOS SDK declarations and libc constants. No platform implementation is copied. The crash fixture independently uses Python's standard plist/subprocess interfaces to release only its own launchd jobs.

## Vercel UI guidance

- [Web Interface Guidelines](https://github.com/vercel-labs/web-interface-guidelines/tree/434b7f91364665f2f733b310ec54809bf8f37937) at `434b7f91364665f2f733b310ec54809bf8f37937` informed the ByteBite Code-specific review checks in `docs/workflows/ui-review.md` and the short entry in `AGENTS.md`. Upstream is MIT licensed, Copyright (c) 2025 Vercel Labs. Its license follows.
- [React Composition Patterns and React Best Practices](https://github.com/vercel-labs/agent-skills/tree/1a2c79d4e6c4a2283dc2c614b6538cbe1ed5ca62/skills) at `1a2c79d4e6c4a2283dc2c614b6538cbe1ed5ca62` informed the project-specific composition and profiling prompts; both skill metadata files identify Vercel as author and specify MIT. No upstream skill files or implementation code are installed or vendored.

```text
MIT License

Copyright (c) 2025 Vercel Labs

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Remote access

- [xterm.js](https://github.com/xtermjs/xterm.js), @xterm/xterm 6.0.0, @xterm/addon-fit 0.11.0 and the [QR Code generator](https://www.nayuki.io/page/qr-code-generator-library) bundled with qrcode.react use the MIT license.

```
Copyright (c) 2017-2019, The xterm.js authors (https://github.com/xtermjs/xterm.js)
Copyright (c) 2014-2016, SourceLair Private Company (https://www.sourcelair.com)
Copyright (c) 2012-2013, Christopher Jeffrey (https://github.com/chjj/)
Copyright (c) 2019, The xterm.js authors (https://github.com/xtermjs/xterm.js)
Copyright (c) Project Nayuki.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

- [qrcode.react 4.2.0](https://github.com/zpao/qrcode.react) renders the host invitation.

```
ISC License

Copyright (c) 2015, Paul O’Shannessy

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT,
INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM
LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR
OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
PERFORMANCE OF THIS SOFTWARE.

This product bundles QR Code Generator, which is available under a
"MIT" license. For details, see src/third-party/qrcodegen.
```

- [Iroh and iroh-relay 1.7.0](https://github.com/n0-computer/iroh) use MIT or Apache-2.0. Their distribution includes the following notice for code derived from Tailscale.

```
BSD 3-Clause License

Copyright (c) 2020 Tailscale Inc & AUTHORS.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
