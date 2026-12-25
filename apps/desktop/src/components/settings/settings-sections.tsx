import type { SceneId } from '@/components/brand/scenes'
import type { TimelineDetail } from '@/components/session-timeline/timeline-detail'
import { Switch } from '@/components/ui/switch'
import { shortcutLabel } from '@/lib/shortcuts'
import { ChoiceRow, SettingsGroup, SettingsRow } from './settings-rows'

export type SidebarViewSetting = 'projects' | 'activity'
export type SidebarSettingsValue = { sidebarView: SidebarViewSetting }
export type ThemeSetting = 'system' | 'light' | 'dark'
export type MotionSetting = 'system' | 'full' | 'reduced'
export type PaletteSetting = 'neutral' | 'warm' | 'cool' | 'midnight' | 'forest' | 'graphite'
export type ContrastSetting = 'standard' | 'high'
export type FontSetting = 'system' | 'geist'
export type TranslucencySetting = 'off' | 'min' | 'low' | 'mediumLow' | 'medium' | 'high' | 'max'
export type AppearanceSettingsValue = {
  theme: ThemeSetting
  palette: PaletteSetting
  contrast: ContrastSetting
  /** System follows the system's reduced-motion setting (GEN-47). */
  motion: MotionSetting
  /** What moves behind New session (D-98). */
  scene: SceneId
  /** One choice for the whole window: the desktop shows through every surface (D-59). */
  providerColors: boolean
  translucency: TranslucencySetting
  /** The sans face, interface size and code size; every text size follows them (D-59). */
  font: FontSetting
  uiFontSize: number
  codeFontSize: number
}

export function SidebarSettingsGroup({
  value,
  onValueChange
}: {
  value: SidebarSettingsValue
  onValueChange(value: SidebarSettingsValue): void
}) {
  return (
    <SettingsGroup title="Sidebar">
      <ChoiceRow
        label="Sidebar view"
        description={`Switch views with ${shortcutLabel('projects-view')} and ${shortcutLabel('activity-view')}. Right-click the view switch to sort Activity.`}
        value={value.sidebarView}
        options={{ projects: 'Projects', activity: 'Activity' }}
        onChange={(sidebarView) => onValueChange({ sidebarView })}
      />
    </SettingsGroup>
  )
}

export function AppearanceSettings({
  value,
  onValueChange: onChange
}: {
  value: AppearanceSettingsValue
  onValueChange: (value: AppearanceSettingsValue) => void
}) {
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
        <SettingsRow label="Provider colors" description="Use brand colors for harness icons and usage charts.">
          <Switch
            aria-label="Provider colors"
            checked={value.providerColors}
            onCheckedChange={(providerColors) => onChange({ ...value, providerColors })}
          />
        </SettingsRow>
        <SettingsRow label="High contrast" description="Make text and dividers stand out.">
          <Switch
            aria-label="High contrast"
            checked={value.contrast === 'high'}
            onCheckedChange={(high) => onChange({ ...value, contrast: high ? 'high' : 'standard' })}
          />
        </SettingsRow>
        <ChoiceRow
          label="Motion"
          description="Reduced turns off animations and shows replies as they arrive."
          value={value.motion}
          options={{ system: 'System', full: 'Full', reduced: 'Reduced' }}
          onChange={(motion) => onChange({ ...value, motion })}
        />
        <ChoiceRow
          label="New session scene"
          description="The animated drawing behind the New session page."
          value={value.scene}
          options={{ ocean: 'Ocean', orbit: 'Orbit', koiPond: 'Koi pond', meadow: 'Meadow', migration: 'Migration' }}
          onChange={(scene) => onChange({ ...value, scene })}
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
          description="Applies to code blocks, diffs and command output."
          value={String(value.codeFontSize)}
          options={{ 12: '12 px', 13: '13 px', 14: '14 px' }}
          onChange={(size) => onChange({ ...value, codeFontSize: Number(size) })}
        />
      </SettingsGroup>
      <SettingsGroup title="Transparency" showTitle={false}>
        <ChoiceRow
          label="Transparency"
          description="Show the desktop through the window. Conversations stay more opaque for readability."
          value={value.translucency}
          options={{ off: 'Off', min: '10%', low: '20%', mediumLow: '30%', medium: '40%', high: '60%', max: '80%' }}
          onChange={(translucency) => onChange({ ...value, translucency })}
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
    <SettingsGroup title="Detail level" description="Choose how much of the agent’s work opens by default.">
      <ChoiceRow
        label="Thinking"
        description="Shown when the provider shares it."
        value={value.reasoning}
        options={{ hidden: 'Hidden', folded: 'Folded', open: 'Open' }}
        onChange={(reasoning) => onChange({ ...value, reasoning })}
      />
      <SettingsRow label="Expand tool calls" description="When off, reads, edits and searches start folded.">
        <Switch
          aria-label="Expand tool calls"
          checked={value.toolCalls === 'open'}
          onCheckedChange={(open) => onChange({ ...value, toolCalls: open ? 'open' : 'folded' })}
        />
      </SettingsRow>
      <SettingsRow label="Expand command output" description="When off, output starts folded below each command.">
        <Switch
          aria-label="Expand command output"
          checked={value.commandOutput === 'open'}
          onCheckedChange={(open) => onChange({ ...value, commandOutput: open ? 'open' : 'folded' })}
        />
      </SettingsRow>
    </SettingsGroup>
  )
}
