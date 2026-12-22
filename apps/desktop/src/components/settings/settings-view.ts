export type SettingsPageId =
  | 'general'
  | 'dashboard'
  | 'sessions'
  | 'archive'
  | 'appearance'
  | 'session-view'
  | 'notifications'
  | 'providers'
  | 'usage'

export type ChoiceView<T extends string> = { value: T; label: string }
