/** An agent's name on the first run, where a default instance has no profile name of its own. */
export const agentName = {
  Codex: 'Codex',
  Claude: 'Claude Code',
  Antigravity: 'Antigravity',
  OpenCode: 'OpenCode'
} as const

/** Optional Terminal commands shared by first run and Settings. The app only copies them. */
export const installCommands = {
  Codex: 'npm install -g @openai/codex',
  Claude: 'npm install -g @anthropic-ai/claude-code'
} as const

/** A model catalog can include free models even with no connected accounts. */
export const openCodeCatalog = {
  label: 'Models listed',
  detail: 'OpenCode checks access to the selected model when you send a message.'
} as const
