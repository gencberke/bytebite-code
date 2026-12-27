import type { Scene } from '@/components/brand/scene-definition'
import type { SceneId } from '@/components/brand/scenes'
import type { SceneBehindText, SceneMovement, SceneStrength } from '@/components/brand/scene-backdrop'
import type { TimelineDetail } from '@/components/session-timeline/timeline-detail'
import { isWindowsPlatform, supportsWindowTransparency } from '@/lib/desktop-platform'
import { ChoiceRow, SettingsGroup, SwitchRow } from './settings-rows'

export type SidebarViewSetting = 'projects' | 'activity'
export type SidebarSettingsValue = { sidebarView: SidebarViewSetting }
export type ThemeSetting = 'system' | 'light' | 'dark'
export type MotionSetting = 'system' | 'full' | 'reduced'
export type PaletteSetting = 'neutral' | 'warm' | 'cool' | 'midnight' | 'forest' | 'graphite'
export type ContrastSetting = 'standard' | 'high'
export type FontSetting = 'system' | 'geist'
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
  palette: PaletteSetting
  contrast: ContrastSetting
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
  /** The sans face, interface size and code size; every text size follows them (D-59). */
  font: FontSetting
  uiFontSize: number
  codeFontSize: number
}

/** Windows offers no 10% or 30% (D-66); main.css paints a saved one as the next level up. */
function windowsTranslucency(value: TranslucencySetting) {
  if (value === 'min') return 'low'
  return value === 'mediumLow' ? 'medium' : value
}

/** Theme and Text hold choices, Color holds switches: a group keeps to one kind of control. */
export function AppearanceSettings({
  value,
  onValueChange: onChange
}: {
  value: AppearanceSettingsValue
  onValueChange: (value: AppearanceSettingsValue) => void
}) {
  const transparency = {
    label: 'Transparency',
    description: 'Shows the desktop through the window. Conversations stay more opaque.',
    onChange: (translucency: TranslucencySetting) => onChange({ ...value, translucency })
  }
  return (
    <>
      <SettingsGroup title="Theme" showTitle={false}>
        <ChoiceRow
          label="Theme"
          value={value.theme}
          options={{ system: 'System', light: 'Light', dark: 'Dark' }}
          onChange={(theme) => onChange({ ...value, theme })}
        />
        <ChoiceRow
          label="Color theme"
          value={value.palette}
          options={{
            neutral: 'Neutral',
            warm: 'Warm',
            cool: 'Cool',
            midnight: 'Midnight',
            forest: 'Forest',
            graphite: 'Graphite'
          }}
          onChange={(palette) => onChange({ ...value, palette })}
        />
        {supportsWindowTransparency &&
          (isWindowsPlatform ? (
            <ChoiceRow
              {...transparency}
              value={windowsTranslucency(value.translucency)}
              options={{ off: 'Off', low: '20%', medium: '40%', high: '60%', max: '80%' }}
            />
          ) : (
            <ChoiceRow
              {...transparency}
              value={value.translucency}
              options={{ off: 'Off', min: '10%', low: '20%', mediumLow: '30%', medium: '40%', high: '60%', max: '80%' }}
            />
          ))}
        <ChoiceRow
          label="Motion"
          description="Reduced turns off animations and shows replies as they arrive."
          value={value.motion}
          options={{ system: 'System', full: 'Full', reduced: 'Reduced' }}
          onChange={(motion) => onChange({ ...value, motion })}
        />
      </SettingsGroup>
      <SettingsGroup title="Text">
        <ChoiceRow
          label="Font"
          value={value.font}
          options={{ system: 'System', geist: 'Geist' }}
          onChange={(font) => onChange({ ...value, font })}
        />
        <ChoiceRow
          label="Interface size"
          value={String(value.uiFontSize)}
          options={{ 10: '10 px', 11: '11 px', 12: '12 px', 13: '13 px', 14: '14 px', 15: '15 px', 16: '16 px' }}
          onChange={(size) => onChange({ ...value, uiFontSize: Number(size) })}
        />
        <ChoiceRow
          label="Code size"
          description="Code blocks, diffs and command output."
          value={String(value.codeFontSize)}
          options={{ 12: '12 px', 13: '13 px', 14: '14 px' }}
          onChange={(size) => onChange({ ...value, codeFontSize: Number(size) })}
        />
      </SettingsGroup>
      <SettingsGroup title="Color">
        <SwitchRow
          label="High contrast"
          description="Makes text and dividers stand out."
          checked={value.contrast === 'high'}
          onChange={(high) => onChange({ ...value, contrast: high ? 'high' : 'standard' })}
        />
        <SwitchRow
          label="Provider colors"
          description="Brand colors for provider icons and usage charts."
          checked={value.providerColors}
          onChange={(providerColors) => onChange({ ...value, providerColors })}
        />
      </SettingsGroup>
    </>
  )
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
