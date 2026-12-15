// Daily flows no automatic check covers, each with what a person does. The one
// list `pnpm check` prints; docs/testing.md points here instead of copying it.
export const MANUAL_FLOWS = [
  'Add a Project through the macOS folder chooser (PJ1, PJ2, PJ5, PJ6 with BYTEBITE_CODE_MANUAL_PICKER=1).',
  'Pick a file with the native attachment picker (attachments-native-pick).',
  'Keyboard focus and pointer cases F1–F6 (--ui-focus), with physical input on an unlocked screen.',
  'Compare the pictures of the visual-only parity cases appearance, main, approval, interrupt, failure, version, diff-large and diff-unavailable (--ui-parity); C1, C2, C4, C5, T7 and workspace-changes cover their behavior.',
  'Start the ordinary (non-test) host build; the check compiles it but never starts it.',
  'Compare the scripted providers with the real Codex and Claude CLIs: CL1–CL6, L1–L4 and the installed cases.'
]
