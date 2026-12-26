import type { SceneId } from '@/components/brand/scenes'
import { ClipboardWriter } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { useContext, useEffect, useState } from 'react'
import { RowError } from './provider-parts'
import { ChoiceRow, SettingsGroup, SettingsRow, SwitchRow } from './settings-rows'
import type { AppearanceSettingsValue, OwnScenesView, SceneSetting } from './settings-sections'

const appScenes: Record<'none' | SceneId, string> = {
  none: 'None',
  ocean: 'Ocean',
  orbit: 'Orbit',
  koiPond: 'Koi pond',
  meadow: 'Meadow',
  migration: 'Migration',
  wormRoad: 'Worm Road'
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

/** The Scene page: the drawing behind New session, how it moves, and how to add one. */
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
  return (
    <>
      <SettingsGroup title="Scene" showTitle={false}>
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
              value={value.sceneStrength}
              options={{ subtle: 'Subtle', standard: 'Standard', bold: 'Bold' }}
              onChange={(sceneStrength) => onChange({ ...value, sceneStrength })}
            />
            <SwitchRow
              label="Show in sessions"
              description="Also plays the scene beside conversations, clear of the text."
              checked={value.sceneInSessions}
              onChange={(sceneInSessions) => onChange({ ...value, sceneInSessions })}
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
