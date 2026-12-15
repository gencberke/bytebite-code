/** An agent's name on the first run, where a default instance has no profile name of its own. */
export const agentName = { Codex: 'Codex', Claude: 'Claude Code', Antigravity: 'Antigravity', OpenCode: 'OpenCode' } as const

/** Optional Terminal commands shared by first run and Settings. The app only copies them. */
export const installCommands = {
  Codex: 'npm install -g @openai/codex',
  Claude: 'npm install -g @anthropic-ai/claude-code'
} as const
