import type {
  AttachmentView,
  ContextUsageView,
  EffortLevelView,
  FileMentionsView,
  ModelView,
  QueuedMessageView,
  RuntimeModeView,
  SessionOptionView,
  SlashMenuView
} from './composer-view'
import timingChart from '@/fixtures/assets/chat-image-sample.svg'
import appIcon from '@/fixtures/assets/app-icon-mark.jpg'
import hammerhead from '@/fixtures/assets/app-icon-character.jpg'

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

/**
 * OpenCode's models as `opencode models` lists them: labelled with their ids, and with no effort
 * levels until a first Session reports them (GEN-302).
 */
export const openCodeModels: ModelView[] = [
  { id: 'opencode/big-pickle', label: 'opencode/big-pickle' },
  { id: 'opencode/deepseek-v4.1-flash-free', label: 'opencode/deepseek-v4.1-flash-free' }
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

/** GEN-281: a ready draft image shows a thumbnail of the prepared image (sample pictures here). */
export const draftImages: AttachmentView[] = [
  { id: 'd1', kind: 'image', name: 'turn-timing.png', status: 'ready', previewUrl: timingChart },
  { id: 'd2', kind: 'image', name: 'app-icon.png', status: 'ready', previewUrl: appIcon },
  { id: 'd3', kind: 'image', name: 'hammerhead.png', status: 'ready', previewUrl: hammerhead }
]
export const mixedDraftAttachments: AttachmentView[] = [
  draftImages[0]!,
  { id: 'd4', kind: 'file', name: 'decisions.md', status: 'ready' },
  draftImages[2]!,
  { id: 'd5', kind: 'image', name: 'composer.png', status: 'pending' }
]
/** The middle image's thumbnail could not be made: it keeps the icon and still sends. */
export const failedThumbnailAttachments: AttachmentView[] = [
  draftImages[0]!,
  { id: 'd6', kind: 'image', name: 'scan.png', status: 'ready' },
  draftImages[1]!
]
export const imageDraft =
  'Look at these three screenshots together. The first shows how long each Turn took, the second the app icon. ' +
  'In the third, compare how the attachments line up with the text.'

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

/** A provider's own list as the `/` menu shows it (GEN-75): Claude Code's commands and Skills. */
export const providerSlashMenu: SlashMenuView = {
  items: [
    {
      id: 'command:compact',
      kind: 'command',
      token: '/compact',
      label: 'compact',
      description: 'Clear conversation history but keep a summary in context',
      hint: '[instructions for summarization]'
    },
    { id: 'command:context', kind: 'command', token: '/context', label: 'context', description: 'Show current context usage' },
    {
      id: 'command:init',
      kind: 'command',
      token: '/init',
      label: 'init',
      description: 'Initialize a new CLAUDE.md file with codebase documentation'
    },
    {
      id: 'skill:code-review',
      kind: 'skill',
      token: '/code-review',
      label: 'code-review',
      description: 'Review the current diff for correctness bugs',
      scope: 'Project',
      hint: '[focus]'
    },
    {
      id: 'skill:write-tests',
      kind: 'skill',
      token: '/write-tests',
      label: 'write-tests',
      description: 'Add tests for the code you just changed',
      scope: 'User'
    },
    {
      id: 'skill:release-tools:release-notes',
      kind: 'skill',
      token: '/release-tools:release-notes',
      label: 'release-tools:release-notes',
      description: 'Draft release notes from the commits since the last tag',
      scope: 'release-tools'
    }
  ]
}

export const fileMentionSamples = {
  ready: {
    load: async () => ({
      files: ['README.md', 'apps/desktop/README.md', 'docs/Read me (first).md'],
      folders: ['docs/reading'],
      partial: false
    })
  },
  loading: { load: () => new Promise<never>(() => {}) },
  unavailable: {},
  failed: { load: async () => null },
  partial: { load: async () => ({ files: ['README.md'], folders: [], partial: true }) }
} satisfies Record<string, FileMentionsView>
