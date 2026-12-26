// Fallbacks when the engine supplied no reason.
export const providerSaveFailed = 'Provider settings could not be saved.'
export const providerRemoveFailed = 'The provider could not be removed.'
export const providerAddFailed = 'The provider could not be added.'
export const providerInstallFailed = 'The installation could not start.'
export const providerSignInFailed = 'The sign-in could not start.'

/** Official CLI guides. Never construct a setup link from an executable path or check error. */
export const installGuides = {
  Codex: 'https://developers.openai.com/codex/cli/',
  Claude: 'https://code.claude.com/docs/en/setup#install-claude-code',
  Antigravity: 'https://antigravity.google/docs/cli/getting-started',
  OpenCode: 'https://opencode.ai/docs/'
} as const

/** Who makes each agent, for someone choosing one by name for the first time. */
export const providerMakers = {
  Codex: 'OpenAI’s coding agent',
  Claude: 'Anthropic’s coding agent',
  Antigravity: 'Google’s coding agent',
  OpenCode: 'Open source agent for many model providers'
} as const

/** What stays when a provider leaves; its command-line tool and sign-in are never touched. */
export const removalKeeps = (account: boolean) =>
  account
    ? 'ByteBite Code forgets this account. Its files and sign-in stay on this computer.'
    : 'It leaves your lists and stops being checked. Its command-line tool and sign-in stay on this computer, and you can add it back at any time.'

/**
 * What its sessions lose: a provider can come back as itself, an account the user added cannot. The
 * count leaves archived sessions out, so removing an account always says they stop too.
 */
export function removalCosts(account: boolean, sessions: number) {
  if (!sessions)
    return account
      ? 'Archived sessions that use this account stay readable but cannot continue, even if you add it again.'
      : undefined
  const one = sessions === 1
  const they = one ? 'it' : 'they'
  if (account)
    return `${one ? '1 session uses' : `${sessions} sessions use`} this account, not counting archived ones. You can still read ${one ? 'it' : 'them'}, but ${they} cannot continue, even if you add the account again.`
  return `${one ? '1 session uses it. Its' : `${sessions} sessions use it. Their`} history stays, and ${they} can continue once you add it back.`
}
