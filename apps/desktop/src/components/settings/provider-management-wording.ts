// Fallbacks when the engine supplied no reason.
export const providerSaveFailed = 'Provider settings could not be saved.'
export const providerRemoveFailed = 'Provider instance could not be removed.'
export const providerSignInFailed = 'The sign-in could not start.'

/** Official CLI guides. Never construct a setup link from an executable path or check error. */
export const installGuides = {
  Codex: 'https://developers.openai.com/codex/cli/',
  Claude: 'https://code.claude.com/docs/en/setup#install-claude-code',
  Antigravity: 'https://antigravity.google/docs/cli/getting-started',
  OpenCode: 'https://opencode.ai/docs/'
} as const
