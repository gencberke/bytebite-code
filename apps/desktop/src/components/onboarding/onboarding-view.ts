import type { ProviderView } from '@/components/session-list/session-list-view'

/** The first-run steps, in order: a welcome, the agents on this Mac, then a few basics. */
export type OnboardingStep = 'welcome' | 'agents' | 'basics'

export const onboardingSteps: OnboardingStep[] = ['welcome', 'agents', 'basics']

/**
 * One agent the app supports and what its check found. `unsupported` still works with a
 * warning; `incompatible` is a version known to be broken, so it cannot start work (D-54).
 */
export type OnboardingAgentView = {
  id: string
  provider: ProviderView
  status: 'checking' | 'ready' | 'missing' | 'signed-out' | 'unsupported' | 'incompatible' | 'failed'
  version?: string
  /** Why the agent cannot start, in the check's own words. */
  reason?: string
  /** What to run in a terminal to install it or sign in, when the app knows the command. */
  command?: string
}

/** Whether a check lets the agent start work. */
export function agentCanStart(agent: OnboardingAgentView) {
  return agent.status === 'ready' || agent.status === 'unsupported'
}
