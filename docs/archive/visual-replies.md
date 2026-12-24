> Historical assignment retired 2026-12-25 from `docs/plans/visual-replies.md`. Original statuses, links and steps confer no authority or acceptance. See [visual-replies](../specs/visual-replies.md). Separate scope remains with [GEN-371](https://linear.app/gencberke/issue/GEN-371), [GEN-38](https://linear.app/gencberke/issue/GEN-38).

# Visual replies in chat

Status: active

[GEN-357](https://linear.app/gencberke/issue/GEN-357) covers the owner's December 22 request to help agents explain a result visually only when it earns its space. The owner chose local, restricted HTML and on-demand diagram and formula dependencies. The lead owns completion, integration, the agent introduction and checks. The code renderer and table writers own their respective blocks until transfer. The [reply contract](../specs/visual-replies.md) and [chat design](../design/surfaces.md) govern the result.

1. Record the baseline build, compare T3 Code's publishing and Markdown paths, and exercise the existing assistant reply through history.
2. Keep one authoritative Markdown answer. Gate enhancements on a ready answer. Connect lazy code, diagram, math and visual views, table actions and quoting into the current draft. Limit the agent instruction to appropriate uses. Keep all controls local.
3. Check the application with a scripted peer. Verify source fallback, history, focus, no automatic follow-up, hostile input, ordinary streaming and initial versus deferred bytes. Inspect provisional fixture and app pairs with independent design review and have independent QA review the trust boundary. Run the targeted engine introduction test, affected component and native cases, UI checks, desktop check, documentation checks and quick gate.

No new persistent service, general browser, tool-server UI, arbitrary scripts, or published document workspace. The conversation itself retains each version. The existing pending tool-log highlighting work stays on [GEN-38](https://linear.app/gencberke/issue/GEN-38).

## Windows linked pages

[GEN-371](https://linear.app/gencberke/issue/GEN-371) integrates the owner's
Windows request for the [linked page contract](../specs/visual-replies.md#linked-pages)
after the [GEN-370](https://linear.app/gencberke/issue/GEN-370) probe. The lead
owns the Windows host, capability check, shared source and native evidence.
The existing card and one-use workspace reader stay shared with macOS.

The isolated experiment on WebView2 159.0.4402.78 used Tauri 2.12.5 and a
private build of Wry 0.57.2. It restricted Wry's IPC setup and main-frame
scripts to the top document. The host command worked and the sandboxed
children had no Tauri globals or Wry IPC object. The host received only its
own WebView2 test message. With the page CSP alone, preconnect and WebRTC
still reached local listeners. Adding `Connection-Allowlist: ()` stopped
observed TCP and UDP traffic. WebRTC could still create a peer, so count
packets as well as checking the JavaScript result. DNS was not measured.

Keep both [Windows cases](../testing-native.md#windows-linked-pages) and
the independent isolation review on the same implementation. Verify the
release package separately before shipping. If the runtime cannot enforce
the policy, preserve source access and withhold the agent instruction.

## Implementation review

- **State:** no blocking findings
- **Last review:** Independent strict reviewer `windows_qa`, 2026-12-23, GEN-371 on `14e36278..6161ee24`. Rechecked the Windows isolation boundary, vendored Wry changes, final card waits and native evidence against the outgoing commits. No push blocker. The first paint waits for the frame checks (up to two seconds) and then a host acknowledgement with no separate timeout. No stall was observed.
- **Earlier Windows review:** Independent QA agent `windows_qa`, 2026-12-23, GEN-371 on `780a45dd` with native source identity `251099259f6208d24be5cc4e43658d290451662d0474ba5c867608b7cfd784c3`. Reviewed the Wry guards, capability check, origin and host policy, scripted app and fallback results, card comparisons and local DNS controls. No blocking findings. Packaged and macOS builds remain separate checks.
- **Previous review:** Independent QA agent `isolation`, 2026-12-22, GEN-357 production code through tree `c7881ea4ca6ec77f629fe5fb855515e17dc89bcf` on `9e388964`. Rechecked disclosure state, listener lifetime and merged composer/history paths after the syntax review at `d2ed615dbeaf93593b64ea347acce0d15ade3369`. Earlier reviews at `dd022e2036624a345a0a13ad53496c981bc5f961` and `649ca6e95a9a6674f089a582a04d464ed9a49385` led to macro and slider bounds, preserving small nonzero numbers, cache-only expanded images and clearing stale selections. The lead checked the final switch to the shared floating surface on the quote button at `cdb5f5c911f6db233587a85281d56d50c0e833c0`. No execution, provider or draft blocker found. Synchronous parsing is input-bounded, with no hard wall-time limit.
- **Open findings:** none in implementation review.

## Verification

The scripted native reply exercises streaming, both tabs, a slider, disclosures, full-size views, sorting, protected source fallback, quoting and a history revisit with one provider Turn. The initial comparison showed inconsistent cold syntax colors and unequal lane widths. Independent designer `visual_design` flagged the slider track, inputs resetting during source inspection and the disclosure closing in the expanded view. The updated implementation shares local state, keeps the mounted view while inspecting source, uses the conversation width and corrects contrast. The native driver also needed to clear the neutral palette attribute and target the actual fallback before capturing. The [spec](../specs/visual-replies.md#library-evaluation) records the rejected trials and final asset comparison.

Use the [issue](https://linear.app/gencberke/issue/GEN-357) for the tested revision, pictures and owner acceptance. Programmatic selection, Tab focus and button activation are covered. The driver cannot simulate a trusted hardware Enter on a focused button. Live model choices and release-profile latency remain unverified. The Windows evidence above covers linked pages only.
