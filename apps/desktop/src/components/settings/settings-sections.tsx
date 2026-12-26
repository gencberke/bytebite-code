import type { SceneId } from '@/components/brand/scenes'
import type { SceneMovement, SceneStrength } from '@/components/brand/scene-backdrop'
import type { TimelineDetail } from '@/components/session-timeline/timeline-detail'
import { ClipboardWriter } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { isWindowsPlatform } from '@/lib/desktop-platform'
import { shortcutLabel } from '@/lib/shortcuts'
import { useContext, useEffect, useState } from 'react'
import { RowError } from './provider-parts'
import { ChoiceRow, SettingsGroup, SettingsRow } from './settings-rows'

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
  scenes: { file: string; name: string }[]
  problems: string[]
  /** What the user gives their agent. */
  prompt: string
  onOpenFolder: () => Promise<void>
}

const appScenes: Record<'none' | SceneId, string> = {
  none: 'None',
  ocean: 'Ocean',
  orbit: 'Orbit',
  koiPond: 'Koi pond',
  meadow: 'Meadow',
  migration: 'Migration'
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

/** The app's scenes, then the user's by name. A chosen file that is gone keeps its place in the list. */
function sceneOptions(value: SceneSetting, own: OwnScenesView | undefined) {
  const options: Record<string, string> = { ...appScenes }
  for (const { file, name } of own?.scenes ?? []) options[`file:${file}`] = name
  if (!(value in options)) options[value] = `${value.slice('file:'.length)} (unavailable)`
  return options as Record<SceneSetting, string>
}

/** How the user adds a scene: the prompt for their agent, the folder it writes to and what went wrong. */
function OwnScenes({ prompt, problems, onOpenFolder }: OwnScenesView) {
  const writeText = useContext(ClipboardWriter)
  const [copied, setCopied] = useState(false)
  const [failure, setFailure] = useState<string>()
  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), 2000)
    return () => window.clearTimeout(timer)
  }, [copied])
  const attempt = async (work: () => Promise<void>, otherwise: string) => {
    setFailure(undefined)
    try {
      await work()
      return true
    } catch (error) {
      setFailure(typeof error === 'string' ? error : otherwise)
      return false
    }
  }
  const shown = failure ? [failure, ...problems] : problems
  return (
    <SettingsRow
      label="Create your own scene"
      description={
        <div className="flex flex-col gap-1.5">
          Copy the prompt and give it to any coding agent. The scene it draws joins the list above.
          {shown.map((problem) => (
            <RowError key={problem}>{problem}</RowError>
          ))}
        </div>
      }
    >
      <div className="ml-auto flex gap-1">
        <Button
          variant="ghost"
          size="sm"
          className="font-normal"
          onClick={() => void attempt(onOpenFolder, 'The scenes folder could not be opened.')}
        >
          Open folder
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() =>
            void attempt(() => writeText(prompt), 'The prompt could not be copied.').then((done) => setCopied(done))
          }
        >
          {copied ? 'Copied' : 'Copy prompt'}
        </Button>
      </div>
    </SettingsRow>
  )
}

/** Windows offers no 10% or 30% (D-66); main.css paints a saved one as the next level up. */
function windowsTranslucency(value: TranslucencySetting) {
  if (value === 'min') return 'low'
  return value === 'mediumLow' ? 'medium' : value
}

export function AppearanceSettings({
  value,
  ownScenes,
  onValueChange: onChange
}: {
  value: AppearanceSettingsValue
  /** Absent where the app has no scenes folder. */
  ownScenes?: OwnScenesView
  onValueChange: (value: AppearanceSettingsValue) => void
}) {
  const transparency = {
    label: 'Transparency',
    description: 'Show the desktop through the window. Conversations stay more opaque for readability.',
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
      </SettingsGroup>
      <SettingsGroup title="Scene">
        <ChoiceRow
          label="New session scene"
          description="The animated drawing behind the New session page."
          value={value.scene}
          options={sceneOptions(value.scene, ownScenes)}
          onChange={(scene) => onChange({ ...value, scene })}
        />
        {value.scene === 'none' ? null : (
          <>
            <ChoiceRow
              label="Scene movement"
              description="The scene also holds still when Motion is reduced."
              value={value.sceneMovement}
              options={{ still: 'Still', slow: 'Slow', normal: 'Normal', lively: 'Lively' }}
              onChange={(sceneMovement) => onChange({ ...value, sceneMovement })}
            />
            <ChoiceRow
              label="Scene strength"
              description="How much the drawing stands out from the background."
              value={value.sceneStrength}
              options={{ subtle: 'Subtle', standard: 'Standard', bold: 'Bold' }}
              onChange={(sceneStrength) => onChange({ ...value, sceneStrength })}
            />
            <SettingsRow label="Show in sessions" description="Also play the scene beside conversations, clear of the text.">
              <Switch
                aria-label="Show in sessions"
                checked={value.sceneInSessions}
                onCheckedChange={(sceneInSessions) => onChange({ ...value, sceneInSessions })}
              />
            </SettingsRow>
          </>
        )}
        {ownScenes ? <OwnScenes {...ownScenes} /> : null}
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
        {isWindowsPlatform ? (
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
        )}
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
