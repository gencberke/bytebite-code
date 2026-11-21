// The words of work modes: the runtime modes offered when the provider sends no catalog, and the
// Plan mode's name in a queued message's settings.
import type { RuntimeModeView } from './composer-view'

export const fallbackRuntimeModes: RuntimeModeView[] = [
  {
    id: 'read-only',
    label: 'Read only',
    description: 'Inspect and plan without changing workspace files.',
    icon: 'ask'
  },
  {
    id: 'workspace-write',
    label: 'Workspace write',
    description: 'Work in the workspace and ask when approval is needed.',
    icon: 'edits'
  },
  {
    id: 'full-access',
    label: 'Full access',
    description: 'Work without approval prompts. Applies to the next turn.',
    icon: 'full',
    warning: true
  }
]

export const planModeLabel = 'Plan'
