import type {
  AttachmentView,
  ContextUsageView,
  EffortLevelView,
  ModelView,
  QueuedMessageView,
  RuntimeModeView,
  SessionOptionView,
  SlashMenuView
} from './composer-view'

// Placeholder modes until the D-7 spec settles the shared set. Orca's four are the stand-in.
export const runtimeModes: RuntimeModeView[] = [
  { id: 'ask', icon: 'ask', label: 'Ask for approval', description: 'Asks before editing files or running commands.' },
  {
    id: 'edits',
    icon: 'edits',
    label: 'Accept edits',
    description: 'Edits files on its own; asks before running commands.'
  },
  {
    id: 'auto',
    icon: 'auto',
    label: 'Approve for me',
    description: 'Runs safe actions on its own; asks for risky ones.'
  },
  {
    id: 'full',
    icon: 'full',
    label: 'Full access',
    description: 'Never asks. Edits files and runs commands on its own.',
    warning: true
  }
]

const claudeEffort: EffortLevelView[] = [
  { id: 'low', label: 'Low' },
  { id: 'medium', label: 'Medium' },
  { id: 'high', label: 'High' },
  { id: 'max', label: 'Max' }
]

export const claudeModels: ModelView[] = [
  {
    id: 'opus',
    label: 'Opus 5.5',
    description: 'Most capable, for long and hard tasks',
    effortLevels: claudeEffort,
    fastMode: true
  },
  {
    id: 'sonnet',
    label: 'Sonnet 5.5',
    description: 'Balanced speed and depth',
    effortLevels: claudeEffort.slice(0, 3)
  },
  { id: 'haiku', label: 'Haiku 5.5', description: 'Fastest, for small edits' }
]

const codexEffort: EffortLevelView[] = [
  { id: 'minimal', label: 'Minimal' },
  { id: 'low', label: 'Low' },
  { id: 'medium', label: 'Medium' },
  { id: 'high', label: 'High' },
  { id: 'xhigh', label: 'Extra high' },
  { id: 'max', label: 'Max' }
]

export const codexModels: ModelView[] = [
  {
    id: 'codex-large',
    label: 'Codex Large',
    description: 'Deep reasoning for complex changes',
    effortLevels: codexEffort,
    fastMode: true
  },
  {
    id: 'codex-mini',
    label: 'Codex Mini',
    description: 'Quick edits and questions',
    effortLevels: codexEffort.slice(0, 4)
  }
]

export const sessionOptions: SessionOptionView[] = [
  {
    kind: 'boolean',
    id: 'long-context',
    label: 'Long context',
    value: false,
    disabledReason: 'Set when the session starts.'
  }
]

export const contextUsage: ContextUsageView = { usedLabel: '84k', windowLabel: '200k', fraction: 0.42 }
export const contextUsageCritical: ContextUsageView = { usedLabel: '186k', windowLabel: '200k', fraction: 0.93 }

export const attachments: AttachmentView[] = [
  { id: 'a1', kind: 'image', name: 'sidebar-dark.png', status: 'ready' },
  { id: 'a2', kind: 'file', name: 'decisions.md', status: 'ready' },
  { id: 'a3', kind: 'image', name: 'composer.png', status: 'pending' },
  { id: 'a4', kind: 'image', name: 'old-shot.png', status: 'unavailable' }
]

export const queuedMessages: QueuedMessageView[] = [
  { id: 'q1', text: 'Also run the fixture gallery in dark mode before you finish.' },
  {
    id: 'q2',
    text: 'Then write the result to docs/design/ui-backlog.md',
    caption: 'Could not be sent. It stays queued.'
  }
]

export const multilineDraft = `Check the composer against the style guide:
- every color comes from a token
- Send keeps its slot while a turn runs
- the model pill never hides`

/**
 * Placeholders: the skills come from the provider (P18); ByteBite Code's own commands are not
 * chosen yet, so these three only reuse actions the session view already has.
 */
export const slashMenu: SlashMenuView = {
  items: [
    { id: 'plan', kind: 'command', token: '/plan', label: 'Plan', description: 'Plan first, then act' },
    { id: 'model', kind: 'command', token: '/model', label: 'Model', description: 'Choose the model and effort' },
    { id: 'fork', kind: 'command', token: '/fork', label: 'Fork', description: 'Continue in a new session from here' },
    {
      id: 'code-review',
      kind: 'skill',
      token: '/code-review',
      label: 'Code Review',
      description: 'Review the current diff for bugs',
      scope: 'User'
    },
    {
      id: 'write-tests',
      kind: 'skill',
      token: '/write-tests',
      label: 'Write Tests',
      description: 'Add tests for the code you just changed',
      scope: 'Project'
    },
    {
      id: 'release-notes',
      kind: 'skill',
      token: '/release-notes',
      label: 'Release Notes',
      description: 'Draft release notes from the commits since the last tag',
      scope: 'Project'
    }
  ]
}
