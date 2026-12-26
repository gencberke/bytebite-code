import type { ApplicationSettingsView, ErrorLogView } from './application-settings-view'
import type { SettingsPageId } from './settings-view'
export const applicationSettings = {
  keepRunning: false,
  autoContinue: false,
  followUpBehavior: 'queue',
  editor: 'system',
  defaultPermission: 'full-access',
  permissionModes: {
    provider: 'Codex: Ask · Claude: Ask',
    'read-only': 'Codex: Read only · Claude: Read only',
    'approval-required': 'Codex: Ask · Claude: Ask',
    auto: 'Codex: Auto · Claude: Auto',
    'full-access': 'Codex: Full access · Claude: Full access'
  },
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

/** The Settings pages the app lists, in its order (`screens/settings-screen.tsx`). */
export const appSettingsPages: SettingsPageId[] = [
  'general',
  'appearance',
  'scene',
  'notifications',
  'sessions',
  'session-view',
  'dashboard',
  'archive',
  'providers',
  'usage'
]
