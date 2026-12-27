import {
  ArchiveIcon,
  BarChartIcon,
  BellIcon,
  ChatsIcon,
  ColorThemeIcon,
  EyeIcon,
  GlobeIcon,
  ImageSquareIcon,
  PluginIcon,
  SettingsSliderIcon,
  SidebarFloatingLeftIcon
} from '@/components/ui/icons'

/**
 * The Settings pages under the names of their groups: the page's own list, and what the ⌘K palette
 * opens by name. A new area, such as remote access, joins as a page here rather than as another
 * group on an existing page.
 */
export const settingsGroups = [
  {
    title: 'App',
    pages: [
      { id: 'general', label: 'General', icon: SettingsSliderIcon },
      { id: 'appearance', label: 'Appearance', icon: ColorThemeIcon },
      { id: 'sidebar', label: 'Sidebar', icon: SidebarFloatingLeftIcon },
      { id: 'scene', label: 'Scene', icon: ImageSquareIcon },
      { id: 'notifications', label: 'Notifications', icon: BellIcon },
      { id: 'remote', label: 'Remote access', icon: GlobeIcon }
    ]
  },
  {
    title: 'Work',
    pages: [
      { id: 'sessions', label: 'Sessions', icon: ChatsIcon },
      { id: 'session-view', label: 'Transcript', icon: EyeIcon },
      { id: 'archive', label: 'Archive', icon: ArchiveIcon }
    ]
  },
  {
    title: 'Agents',
    pages: [
      { id: 'providers', label: 'Providers', icon: PluginIcon },
      { id: 'usage', label: 'Usage', icon: BarChartIcon }
    ]
  }
] as const

export const settingsDestinations = settingsGroups.flatMap(({ pages }) => [...pages])
