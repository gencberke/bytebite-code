import type { SessionController } from '@/app/session-controller'
import type { SettingsPageId } from '@/components/settings/settings-view'

/** The Settings pages this source can fill. Provider pages need a provider source, as Settings itself does. */
export function settingsPages({ source, platform }: SessionController): SettingsPageId[] {
  const { settings, appearance, sidebarPreferences, sessionArchive, inactivityArchive, notifications, usageHistory } =
    source
  return [
    ...(settings ? (['general'] as const) : []),
    ...(appearance ? (['appearance', 'scene'] as const) : []),
    ...(sidebarPreferences ? (['sidebar'] as const) : []),
    ...(settings ? (['session-view', 'sessions'] as const) : []),
    ...(sessionArchive || inactivityArchive ? (['archive'] as const) : []),
    ...(notifications ? (['notifications'] as const) : []),
    ...(platform?.remote ? (['remote'] as const) : []),
    'providers',
    ...(usageHistory ? (['usage'] as const) : [])
  ]
}
