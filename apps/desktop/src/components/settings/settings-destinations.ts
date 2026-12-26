import {
  ArchiveIcon,
  BarChartIcon,
  BellIcon,
  ChatsIcon,
  ColorThemeIcon,
  EyeIcon,
  GridIcon,
  GlobeIcon,
  PluginIcon,
  SettingsSliderIcon
} from '@/components/ui/icons'

/** The Settings pages in their groups: the page's own list, and what the ⌘K palette opens by name. */
export const settingsGroups = [
  [
    { id: 'general', label: 'General', icon: SettingsSliderIcon },
    { id: 'appearance', label: 'Appearance', icon: ColorThemeIcon },
    { id: 'notifications', label: 'Notifications', icon: BellIcon },
    { id: 'remote', label: 'Remote access', icon: GlobeIcon }
  ],
  [
    { id: 'dashboard', label: 'Dashboard', icon: GridIcon },
    { id: 'sessions', label: 'Sessions', icon: ChatsIcon },
    { id: 'session-view', label: 'Transcript', icon: EyeIcon },
    { id: 'archive', label: 'Archive', icon: ArchiveIcon }
  ],
  [
    { id: 'providers', label: 'Providers', icon: PluginIcon },
    { id: 'usage', label: 'Usage', icon: BarChartIcon }
  ]
] as const

export const settingsDestinations = settingsGroups.flat()
