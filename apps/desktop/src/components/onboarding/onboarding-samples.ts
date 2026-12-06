import { providers } from '@/components/session-list/session-list-samples'
import type { OnboardingBasicsValue } from './onboarding'
import type { OnboardingAgentView } from './onboarding-view'

const codex = { id: 'codex', provider: providers.codex }
const claude = { id: 'claude', provider: providers.claude }
const antigravity = { id: 'antigravity', provider: providers.antigravity }
// The app suggests no install command for Antigravity (onboarding-mapping), so its row has none.
const antigravityMissing = {
  ...antigravity,
  status: 'missing',
  reason:
    'Antigravity is not available in PATH or supported install locations. Install Antigravity and retry setup. ' +
    'Searched: /opt/homebrew/bin, /usr/local/bin, /usr/bin, /bin, /Users/you/.local/bin.'
} satisfies OnboardingAgentView
const antigravityReady = { ...antigravity, status: 'ready', version: '1.5.20' } satisfies OnboardingAgentView

export const agentsChecking: OnboardingAgentView[] = [
  { ...codex, status: 'checking' },
  { ...claude, status: 'checking' },
  { ...antigravity, status: 'checking' }
]

export const agentsReady: OnboardingAgentView[] = [
  { ...codex, status: 'ready', version: '0.167.0' },
  { ...claude, status: 'ready', version: '2.1.4' },
  antigravityReady
]

export const agentsPartly: OnboardingAgentView[] = [
  { ...codex, status: 'ready', version: '0.167.0' },
  {
    ...claude,
    status: 'missing',
    reason: 'claude was not found on this Mac.',
    command: 'npm install -g @anthropic-ai/claude-code'
  },
  antigravityReady
]

export const agentsNone: OnboardingAgentView[] = [
  {
    ...codex,
    status: 'signed-out',
    version: '0.167.0',
    reason: 'Codex is installed but not signed in.',
    command: 'codex login'
  },
  {
    ...claude,
    status: 'missing',
    reason: 'claude was not found on this Mac.',
    command: 'npm install -g @anthropic-ai/claude-code'
  },
  antigravityMissing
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
  antigravityReady
]

export const defaultBasics: OnboardingBasicsValue = { theme: 'system', palette: 'neutral', editor: 'system' }
