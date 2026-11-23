import type { ApplicationSettingsView, ErrorLogView } from './application-settings-view'
export const applicationSettings = {
  keepRunning: false,
  autoContinue: false,
  followUpBehavior: 'queue',
  editor: 'system',
  defaultPermissions: [
    {
      provider: 'Codex',
      selected: 'full-access',
      choices: [
        { value: 'read-only', label: 'Read only' },
        { value: 'workspace-write', label: 'Accept edits' },
        { value: 'full-access', label: 'Full access' }
      ]
    },
    {
      provider: 'Claude',
      selected: 'manual',
      choices: [
        { value: 'manual', label: 'Manual' },
        { value: 'accept-edits', label: 'Accept edits' },
        { value: 'full-access', label: 'Full access' }
      ]
    }
  ],
  title: {
    selected: 'default:gpt-6-luna',
    choices: [
      { id: 'default:gpt-6-luna', label: 'Codex · Default · GPT-6 Luna' },
      { id: 'claude-default:claude-haiku-5-5', label: 'Claude · Default · Claude Haiku 5.5' }
    ],
    effort: 'medium',
    efforts: ['low', 'medium', 'high']
  },
  save: { status: 'saved' }
} satisfies ApplicationSettingsView
export const errorLog: ErrorLogView = {
  status: 'ready',
  path: '/mock/application/logs/errors.log',
  content:
    'Mock diagnostic record\nProvider check failed: temporary connection error.\nNo real application log was read.'
}
