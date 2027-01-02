import type { Scene } from '@/components/brand/scene-definition'
import type { SceneId } from '@/components/brand/scenes'
import type { SceneBehindText, SceneMovement, SceneStrength } from '@/components/brand/scene-backdrop'
import type { TimelineDetail } from '@/components/session-timeline/timeline-detail'
import type { ColorThemeId, ThemeColors } from '@/lib/color-theme'
import { ChoiceRow, SettingsGroup } from './settings-rows'

export type ThemeSetting = 'system' | 'light' | 'dark'
export type MotionSetting = 'system' | 'full' | 'reduced'
export type FontSetting = 'system' | 'geist'
export type ConversationFontSetting = FontSetting | 'serif'
export type CodeFontSetting = 'system' | 'classic'
export type TranslucencySetting = 'off' | 'min' | 'low' | 'mediumLow' | 'medium' | 'high' | 'max'
/** No scene, one of the app's, or `file:` and the name of a file of the user's own. */
export type SceneSetting = 'none' | SceneId | `file:${string}`
export const isOwnScene = (scene: SceneSetting): scene is `file:${string}` => scene.startsWith('file:')

/** The scenes in the user's folder, what is wrong with the files that have none, and how to add one. */
export type OwnScenesView = {
  scenes: { file: string; name: string; scene: Scene }[]
  problems: string[]
  /** What the user gives their agent. */
  prompt: string
  onOpenFolder: () => Promise<void>
}

export type AppearanceSettingsValue = {
  theme: ThemeSetting
  palette: ColorThemeId
  /** The user's own colors for a mode, in place of the theme's. */
  lightColors: ThemeColors | null
  darkColors: ThemeColors | null
  /** How far secondary text and dividers stand out, 0 to 100. */
  contrast: number
  /** System follows the system's reduced-motion setting (GEN-47). */
  motion: MotionSetting
  /** What moves behind New session (D-98). */
  scene: SceneSetting
  sceneMovement: SceneMovement
  sceneStrength: SceneStrength
  /** How much of the scene stays behind text. */
  sceneBehindText: SceneBehindText
  /** Whether the scene also plays beside an open Session's conversation. */
  sceneInSessions: boolean
  /** One choice for the whole window: the desktop shows through every surface (D-59). */
  providerColors: boolean
  translucency: TranslucencySetting
  /** The face and size of the interface, the conversation and code; every text size follows them. */
  font: FontSetting
  uiFontSize: number
  conversationWidth: 'narrow' | 'default' | 'wide'
  conversationFont: ConversationFontSetting
  conversationFontSize: number
  codeFont: CodeFontSetting
  codeFontSize: number
}

export function SessionViewSettings({
  detail: value,
  onDetailChange: onChange
}: {
  detail: TimelineDetail
  onDetailChange: (value: TimelineDetail) => void
}) {
  return (
    <SettingsGroup title="Detail level" description="How much of the agent’s work opens by default.">
      <ChoiceRow
        label="Thinking"
        description="Shown when the provider shares it."
        value={value.reasoning}
        options={{ hidden: 'Hidden', folded: 'Folded', open: 'Open' }}
        onChange={(reasoning) => onChange({ ...value, reasoning })}
      />
      <ChoiceRow
        label="Tool calls"
        description="Reads, edits and searches."
        value={value.toolCalls}
        options={{ folded: 'Folded', open: 'Open' }}
        onChange={(toolCalls) => onChange({ ...value, toolCalls })}
      />
      <ChoiceRow
        label="Command output"
        value={value.commandOutput}
        options={{ folded: 'Folded', open: 'Open' }}
        onChange={(commandOutput) => onChange({ ...value, commandOutput })}
      />
    </SettingsGroup>
  )
}
