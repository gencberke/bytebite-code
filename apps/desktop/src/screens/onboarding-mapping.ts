import type { ProviderInstance, ProviderState } from '@/app-source/provider-source'
import type { OnboardingAgentView } from '@/components/onboarding/onboarding-view'
import { agentName } from '@/components/onboarding/onboarding-wording'
import { providerMark, providerVersionLabel } from './provider-mapping'

/**
 * What to run in a terminal for an agent that cannot start yet. Each provider's own installer and
 * sign-in; an update the app can run itself is offered in Settings → Providers instead.
 */
const commands = {
  Codex: {
    missing: 'npm install -g @openai/codex',
    signedOut: 'codex login',
    update: 'npm install -g @openai/codex@latest'
  },
  Claude: {
    missing: 'npm install -g @anthropic-ai/claude-code',
    signedOut: 'claude',
    update: 'npm install -g @anthropic-ai/claude-code@latest'
  }
} as const

function command(instance: ProviderInstance, manualUpdate?: string) {
  // Antigravity's installer and sign-in commands are not confirmed, so none is suggested; nor for
  // OpenCode, as Antigravity (GEN-302 plan, slice 3).
  if (instance.provider === 'Antigravity' || instance.provider === 'OpenCode') return undefined
  const known = commands[instance.provider]
  if (instance.status === 'missing') return known.missing
  if (instance.status === 'signed-out') return known.signedOut
  if (instance.status === 'incompatible') return manualUpdate ?? known.update
  return undefined
}

/** The first run's agent rows from the provider checks; an unchecked instance shows as checking. */
export function onboardingAgents(providers: ProviderState | undefined): OnboardingAgentView[] {
  return (providers?.instances ?? []).map((instance) => {
    const manualUpdate = providers?.updates?.entries.find((entry) => entry.providerInstance === instance.id)
    return {
      id: instance.id,
      provider: {
        ...providerMark(instance.provider),
        name: instance.profile ? instance.name : agentName[instance.provider]
      },
      status: instance.status === 'unchecked' ? 'checking' : instance.status,
      version: providerVersionLabel(instance.provider, instance.version),
      reason: instance.reason ?? undefined,
      command: command(instance, manualUpdate?.manualCommand ?? undefined)
    }
  })
}
