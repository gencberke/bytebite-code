import type { Scene } from '@/components/brand/scene-definition'
import { SceneStill } from '@/components/brand/scene-still'
import type { SceneId } from '@/components/brand/scenes'
import { ClipboardWriter } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { useContext, useEffect, useState } from 'react'
import { RowError } from './provider-parts'
import { ScenePreview, type SceneSurface } from './scene-preview'
import { ChoiceRow, SettingsGroup, SettingsRow, SwitchRow } from './settings-rows'
import type { AppearanceSettingsValue, OwnScenesView, SceneSetting } from './settings-sections'

const appScenes: ['none' | SceneId, string][] = [
  ['none', 'None'],
  ['ocean', 'Ocean'],
  ['orbit', 'Orbit'],
  ['koiPond', 'Koi pond'],
  ['meadow', 'Meadow'],
  ['migration', 'Migration'],
  ['wormRoad', 'Worm Road']
]

/** `scene` is what to draw: nothing for None and for a file that is gone. */
type SceneOption = { id: SceneSetting; label: string; scene?: SceneId | Scene }

/** The app's scenes, then the user's by name. A chosen file that is gone keeps its place in the list. */
function sceneOptions(value: SceneSetting, own: OwnScenesView | undefined): SceneOption[] {
  const options: SceneOption[] = appScenes.map(([id, label]) => ({ id, label, scene: id === 'none' ? undefined : id }))
  for (const { file, name, scene } of own?.scenes ?? []) options.push({ id: `file:${file}`, label: name, scene })
  if (!options.some(({ id }) => id === value))
    options.push({ id: value, label: `${value.slice('file:'.length)} (unavailable)` })
  return options
}

/** The scene the app draws for a choice. The ocean stands in for a file that is gone. */
export function drawnScene(value: SceneSetting, own: OwnScenesView | undefined): SceneId | Scene | undefined {
  if (value === 'none') return undefined
  return sceneOptions(value, own).find(({ id }) => id === value)?.scene ?? 'ocean'
}

/** The scenes as their own drawings, picked from a grid of previews. */
function ScenePicker({
  value,
  options,
  onChange
}: {
  value: SceneSetting
  options: SceneOption[]
  onChange: (value: SceneSetting) => void
}) {
  return (
    <ToggleGroup
      type="single"
      aria-label="Scene"
      className="grid w-full grid-cols-[repeat(auto-fill,minmax(--spacing(24),1fr))]"
      value={value}
      onValueChange={(next) => {
        const option = options.find(({ id }) => id === next)
        if (option) onChange(option.id)
      }}
    >
      {options.map(({ id, label, scene }) => (
        <ToggleGroupItem
          key={id}
          value={id}
          title={label}
          className="h-full flex-col gap-1.5 p-1.5 text-center whitespace-normal"
        >
          {scene ? (
            <SceneStill scene={scene} className="h-14 w-full rounded-md bg-chat-canvas" />
          ) : (
            <span aria-hidden="true" className="h-14 w-full rounded-md bg-chat-canvas" />
          )}
          <span className="line-clamp-2 wrap-anywhere">{label}</span>
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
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
      label="Create a scene"
      description={
        <div className="flex flex-col gap-1.5">
          Copy the prompt and give it to any coding agent. The scene it draws joins the list.
          {shown.map((problem) => (
            <RowError key={problem}>{problem}</RowError>
          ))}
        </div>
      }
    >
      <Button
        variant="outline"
        size="sm"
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
    </SettingsRow>
  )
}

/** The Scene page: a live preview over the choices that shape it, and how to add a scene. */
export function SceneSettings({
  value,
  ownScenes,
  onValueChange: onChange
}: {
  value: AppearanceSettingsValue
  /** Absent where the app has no scenes folder. */
  ownScenes?: OwnScenesView
  onValueChange: (value: AppearanceSettingsValue) => void
}) {
  const [surface, setSurface] = useState<SceneSurface>('launch')
  const options = sceneOptions(value.scene, ownScenes)
  const drawn = drawnScene(value.scene, ownScenes)
  const shown = surface === 'launch' || value.sceneInSessions
  return (
    <>
      <SettingsGroup title="Scene" showTitle={false}>
        <div className="flex flex-col gap-3 px-3 py-2">
          <div className="relative">
            <ScenePreview
              surface={surface}
              scene={shown ? drawn : undefined}
              movement={value.sceneMovement}
              strength={value.sceneStrength}
              behindText={value.sceneBehindText}
            />
            <ToggleGroup
              type="single"
              aria-label="Preview"
              className="absolute top-2 right-2 bg-popover"
              value={surface}
              onValueChange={(next) => {
                if (next === 'launch' || next === 'session') setSurface(next)
              }}
            >
              <ToggleGroupItem value="launch">New session</ToggleGroupItem>
              <ToggleGroupItem value="session">Session</ToggleGroupItem>
            </ToggleGroup>
          </div>
          <p className="px-1 text-xs text-muted-foreground empty:hidden" aria-live="polite">
            {drawn && !shown ? 'Turn on Show in sessions to see the scene here.' : null}
          </p>
          <ScenePicker value={value.scene} options={options} onChange={(scene) => onChange({ ...value, scene })} />
        </div>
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
              value={value.sceneStrength}
              options={{ subtle: 'Subtle', standard: 'Standard', bold: 'Bold' }}
              onChange={(sceneStrength) => onChange({ ...value, sceneStrength })}
            />
            <ChoiceRow
              label="Behind text"
              description="How much of the scene stays where text passes over it."
              value={value.sceneBehindText}
              options={{ clear: 'Clear', faded: 'Faded', visible: 'Visible' }}
              onChange={(sceneBehindText) => onChange({ ...value, sceneBehindText })}
            />
            <SwitchRow
              label="Show in sessions"
              description="Also plays the scene in conversations."
              checked={value.sceneInSessions}
              onChange={(sceneInSessions) => {
                setSurface('session')
                onChange({ ...value, sceneInSessions })
              }}
            />
          </>
        )}
      </SettingsGroup>
      {ownScenes ? (
        <SettingsGroup title="Your scenes">
          <OwnScenes {...ownScenes} />
        </SettingsGroup>
      ) : null}
    </>
  )
}
