# Visual replies in chat

Status: active

[GEN-357](https://linear.app/gencberke/issue/GEN-357) covers the owner's December 22 request to help agents explain a result visually only when it earns its space. The owner chose local, restricted HTML and on-demand diagram and formula dependencies. The lead owns completion, integration, the agent introduction and checks. The code renderer and table writers own their respective blocks until transfer. The [reply contract](../specs/visual-replies.md) and [chat design](../design/surfaces.md) govern the result.

1. Record the baseline build, compare T3 Code's publishing and Markdown paths, and exercise the existing assistant reply through history.
2. Keep one authoritative Markdown answer. Gate enhancements on a ready answer. Connect lazy code, diagram, math and visual views, table actions and quoting into the current draft. Limit the agent instruction to appropriate uses. Keep all controls local.
3. Check the application with a scripted peer. Verify source fallback, history, focus, no automatic follow-up, hostile input, ordinary streaming and initial versus deferred bytes. Inspect provisional fixture and app pairs with independent design review and have independent QA review the trust boundary. Run the targeted engine introduction test, affected component and native cases, UI checks, desktop check, documentation checks and quick gate.

No new persistent service, general browser, tool-server UI, arbitrary scripts, or published document workspace. The conversation itself retains each version. The existing pending tool-log highlighting work stays on [GEN-38](https://linear.app/gencberke/issue/GEN-38).

## Implementation review

- **State:** no blocking findings
- **Last review:** Independent QA agent `isolation`, 2026-12-22, GEN-357 production code through tree `c7881ea4ca6ec77f629fe5fb855515e17dc89bcf` on `9e388964`. Rechecked disclosure state, listener lifetime and merged composer/history paths after the syntax review at `d2ed615dbeaf93593b64ea347acce0d15ade3369`. Earlier reviews at `dd022e2036624a345a0a13ad53496c981bc5f961` and `649ca6e95a9a6674f089a582a04d464ed9a49385` led to macro and slider bounds, preserving small nonzero numbers, cache-only expanded images and clearing stale selections. The lead checked the final switch to the shared floating surface on the quote button at `cdb5f5c911f6db233587a85281d56d50c0e833c0`. No execution, provider or draft blocker found. Synchronous parsing is input-bounded, with no hard wall-time limit.
- **Open findings:** none in implementation review.

## Verification

The scripted native reply exercises streaming, both tabs, a slider, disclosures, full-size views, sorting, protected source fallback, quoting and a history revisit with one provider Turn. The initial comparison showed inconsistent cold syntax colors and unequal lane widths. Independent designer `visual_design` flagged the slider track, inputs resetting during source inspection and the disclosure closing in the expanded view. The updated implementation shares local state, keeps the mounted view while inspecting source, uses the conversation width and corrects contrast. The native driver also needed to clear the neutral palette attribute and target the actual fallback before capturing. The [spec](../specs/visual-replies.md#library-evaluation) records the rejected trials and final asset comparison.

Use the [issue](https://linear.app/gencberke/issue/GEN-357) for the tested revision, pictures and owner acceptance. Programmatic selection, Tab focus and button activation are covered. The driver cannot simulate a trusted hardware Enter on a focused button. Live model choices, Windows and release-profile latency remain unverified.
