import { providers } from '@/components/session-list/session-list-samples'
import type { OnboardingBasicsValue } from './onboarding'
import type { OnboardingAgentView } from './onboarding-view'

const codex = { id: 'codex', provider: providers.codex }
const claude = { id: 'claude', provider: providers.claude }

export const agentsChecking: OnboardingAgentView[] = [
  { ...codex, status: 'checking' },
  { ...claude, status: 'checking' }
]

export const agentsReady: OnboardingAgentView[] = [
  { ...codex, status: 'ready', version: '0.167.0' },
  { ...claude, status: 'ready', version: '2.1.4' }
]

export const agentsPartly: OnboardingAgentView[] = [
  { ...codex, status: 'ready', version: '0.167.0' },
  {
    ...claude,
    status: 'missing',
    reason: 'claude was not found on this Mac.',
    command: 'npm install -g @anthropic-ai/claude-code'
  }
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
  }
]

export const agentsIncompatible: OnboardingAgentView[] = [
  {
    ...codex,
    status: 'incompatible',
    version: '0.160.1',
    reason: 'Codex 0.160.1 is incompatible with ByteBite Code. Install Codex 0.167.0 or newer.',
    command: 'npm install -g @openai/codex@latest'
  },
  { ...claude, status: 'ready', version: '2.1.4' }
]

export const defaultBasics: OnboardingBasicsValue = { theme: 'system', palette: 'neutral', editor: 'system' }
