import { providers } from '@/components/session-list/session-list-samples'
import type { OnboardingBasicsValue } from './onboarding'
import { installGuides, providerMakers } from '../settings/provider-management-wording'
import type { OnboardingAgentView, OnboardingRemovedAgentView } from './onboarding-view'

const codex = { id: 'codex', provider: providers.codex }
const claude = { id: 'claude', provider: providers.claude }
const antigravity = { id: 'antigravity', provider: providers.antigravity }
// The app suggests no install command for Antigravity (onboarding-mapping), so its row has none.
const antigravityMissing = {
  ...antigravity,
  status: 'missing',
  reason:
    'Antigravity is not available in PATH or supported install locations. Install Antigravity and retry setup. ' +
    'Searched: /opt/homebrew/bin, /usr/local/bin, /usr/bin, /bin, /Users/you/.local/bin.',
  installGuide: installGuides.Antigravity
} satisfies OnboardingAgentView
const antigravityReady = { ...antigravity, status: 'ready', version: '1.5.20' } satisfies OnboardingAgentView
// GEN-302: OpenCode is listed fourth and, as Antigravity, has no install or sign-in command.
const opencode = { id: 'opencode', provider: providers.opencode }
const opencodeMissing = {
  ...opencode,
  status: 'missing',
  reason:
    'OpenCode is not available in PATH or supported install locations. Install OpenCode and retry setup. ' +
    'Searched: /opt/homebrew/bin, /usr/local/bin, /usr/bin, /bin, /Users/you/.opencode/bin.',
  installGuide: installGuides.OpenCode
} satisfies OnboardingAgentView
const opencodeReady = { ...opencode, status: 'ready', version: '2.4.5' } satisfies OnboardingAgentView

export const agentsChecking: OnboardingAgentView[] = [
  { ...codex, status: 'checking' },
  { ...claude, status: 'checking' },
  { ...antigravity, status: 'checking' },
  { ...opencode, status: 'checking' }
]

export const agentsReady: OnboardingAgentView[] = [
  { ...codex, status: 'ready', version: '0.167.0' },
  { ...claude, status: 'ready', version: '2.1.4' },
  antigravityReady,
  opencodeReady
]

export const agentsPartly: OnboardingAgentView[] = [
  { ...codex, status: 'ready', version: '0.167.0' },
  {
    ...claude,
    status: 'missing',
    reason: 'claude was not found on this Mac.',
    command: 'npm install -g @anthropic-ai/claude-code',
    installGuide: installGuides.Claude
  },
  antigravityReady,
  opencodeReady
]

export const agentsNone: OnboardingAgentView[] = [
  {
    ...codex,
    status: 'signed-out',
    version: '0.167.0',
    reason: 'Codex is not signed in. Sign in from Settings → Providers, then retry setup.'
  },
  {
    ...claude,
    status: 'missing',
    reason: 'claude was not found on this Mac.',
    command: 'npm install -g @anthropic-ai/claude-code',
    installGuide: installGuides.Claude
  },
  antigravityMissing,
  opencodeMissing
]

/** What the app can install itself: one waits, one installs and one install failed. */
export const agentsInstalling: OnboardingAgentView[] = [
  { ...codex, status: 'missing', installable: true, installGuide: installGuides.Codex },
  {
    ...claude,
    status: 'missing',
    installable: true,
    installGuide: installGuides.Claude,
    command: 'npm install -g @anthropic-ai/claude-code',
    install: { running: true, error: null }
  },
  { ...antigravityMissing, installable: true },
  {
    ...opencodeMissing,
    installable: true,
    install: { running: false, error: 'The installer could not reach opencode.ai. Check your connection.' }
  }
]

/** A sign-in started on Codex's own row, beside a ready agent. */
export const agentsSigningIn: OnboardingAgentView[] = [
  {
    ...codex,
    status: 'signed-out',
    signIn: { running: true, url: 'https://auth.example.com/oauth/authorize', error: null }
  },
  { ...claude, status: 'ready', version: '2.1.4' }
]

/** A sign-in that timed out, a rejected account and a check that failed. */
export const agentsTroubled: OnboardingAgentView[] = [
  {
    ...codex,
    status: 'signed-out',
    signIn: { running: false, url: null, error: 'The sign-in timed out. Try again.' }
  },
  {
    ...claude,
    status: 'failed',
    signInRejected: true,
    reason: 'Claude Code rejected its saved sign-in. Sign in again.'
  },
  { ...antigravity, status: 'failed', reason: 'Antigravity did not answer its check in time.' }
]

/** Every agent needs something, more than the smallest window holds. */
export const agentsAllNeedWork: OnboardingAgentView[] = [
  {
    ...codex,
    status: 'incompatible',
    version: '0.160.1',
    reason: 'Codex 0.160.1 is incompatible with ByteBite Code. Install Codex 0.167.0 or newer.',
    command: 'npm install -g @openai/codex@latest'
  },
  {
    ...claude,
    status: 'missing',
    reason: 'claude was not found on this Mac.',
    command: 'npm install -g @anthropic-ai/claude-code',
    installGuide: installGuides.Claude
  },
  { ...antigravity, status: 'failed', reason: 'Antigravity did not answer its check in time.' },
  opencodeMissing
]

export const removedAgents: OnboardingRemovedAgentView[] = [
  { ...antigravity, maker: providerMakers.Antigravity },
  { ...opencode, maker: providerMakers.OpenCode }
]

export const agentsIncompatible: OnboardingAgentView[] = [
  {
    ...codex,
    status: 'incompatible',
    version: '0.160.1',
    reason: 'Codex 0.160.1 is incompatible with ByteBite Code. Install Codex 0.167.0 or newer.',
    command: 'npm install -g @openai/codex@latest'
  },
  { ...claude, status: 'ready', version: '2.1.4' },
  antigravityReady,
  opencodeReady
]

// GEN-302: an older OpenCode beside ready agents; there is no update command to show.
export const agentsOpenCodeOld: OnboardingAgentView[] = [
  { ...codex, status: 'ready', version: '0.167.0' },
  { ...claude, status: 'ready', version: '2.1.4' },
  antigravityReady,
  {
    ...opencode,
    status: 'unsupported',
    version: '2.4.1',
    reason: 'OpenCode 2.4.1 is outside the supported range. Install OpenCode 2.4.2 or newer.'
  }
]

export const defaultBasics: OnboardingBasicsValue = { theme: 'system', palette: 'neutral', editor: 'system' }
