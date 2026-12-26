import type { ProviderInstance, ProviderState } from '@/app-source/provider-source'
import type { OnboardingAgentView, OnboardingRemovedAgentView } from '@/components/onboarding/onboarding-view'
import { agentName, installCommands } from '@/components/onboarding/onboarding-wording'
import { installGuides, providerMakers } from '@/components/settings/provider-management-wording'
import { providerMark, providerVersionLabel } from './provider-mapping'

/**
 * What to run in a terminal for an agent that cannot start yet. Signing in happens on its row, and
 * an update the app can run itself is offered in Settings → Providers instead.
 */
const commands = {
  Codex: {
    missing: installCommands.Codex,
    update: 'npm install -g @openai/codex@latest'
  },
  Claude: {
    missing: installCommands.Claude,
    update: 'npm install -g @anthropic-ai/claude-code@latest'
  }
} as const

function command(instance: ProviderInstance, manualUpdate?: string) {
  // Antigravity's installer command is not confirmed, so none is suggested; nor for
  // OpenCode, as Antigravity (GEN-302 plan, slice 3).
  if (instance.provider === 'Antigravity' || instance.provider === 'OpenCode') return undefined
  const known = commands[instance.provider]
  if (instance.status === 'missing') return known.missing
  if (instance.status === 'incompatible') return manualUpdate ?? known.update
  return undefined
}

/** The first run's agent rows from the provider checks; an unchecked instance shows as checking. */
export function onboardingAgents(providers: ProviderState | undefined, canInstall = false): OnboardingAgentView[] {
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
      command: command(instance, manualUpdate?.manualCommand ?? undefined),
      installGuide: instance.status === 'missing' ? installGuides[instance.provider] : undefined,
      // A path the user chose is theirs to correct; an install elsewhere would not be used.
      installable: canInstall && !instance.profile?.executablePath,
      install: instance.install,
      ...(instance.status === 'failed' && instance.authenticationRejected ? { signInRejected: true } : {}),
      signIn: instance.signIn
    }
  })
}

/** The agents the user took off the list, by the name the first run uses for them. */
export function onboardingRemovedAgents(providers: ProviderState | undefined): OnboardingRemovedAgentView[] {
  return (providers?.removed ?? []).map(({ id, provider }) => ({
    id,
    provider: { ...providerMark(provider), name: agentName[provider] },
    maker: providerMakers[provider]
  }))
}
