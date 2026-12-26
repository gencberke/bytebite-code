// The words of work modes: the runtime modes offered when the provider sends no catalog, and the
// Plan mode's name in a queued message's settings.
import type { RuntimeModeView } from './composer-view'

export const fallbackRuntimeModes: RuntimeModeView[] = [
  {
    id: 'read-only',
    label: 'Read only',
    description: 'Inspect files without writing or asking for permission.',
    icon: 'read'
  },
  { id: 'manual', label: 'Ask', description: 'Ask before edits and other actions that need approval.', icon: 'ask' },
  {
    id: 'full-access',
    label: 'Full access',
    description: 'Skip routine approvals. Provider restrictions still apply.',
    icon: 'full',
    warning: true
  }
]

export const planModeLabel = 'Plan'
