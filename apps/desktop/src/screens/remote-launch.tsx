import { useContext, useMemo, useSyncExternalStore, type ReactNode } from 'react'
import { useRemoteLaunch } from '@/app/use-remote-launch'
import type { SessionController } from '@/app/session-controller'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { DraftState } from '@/generated/contracts'
import { RemoteSessionContext } from '@/components/remote/session-context'
import { RemoteLaunchPicker } from '@/components/remote/launch-picker'
import { LaunchActions } from '@/components/remote/environment'
import { NewSessionLaunch, newSessionPlaceholder } from '@/components/new-session/new-session-launch'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { LaunchImport } from './session-launch'
import { ComposerPane } from './session-composer'
import { orderedSessions } from './session-list-mapping'
import { useChosenScene } from './custom-scenes'

export function RemoteLaunchPane({
  controller,
  setup,
  active,
  covered,
  onInspect,
  notices
}: {
  controller: SessionController
  setup?: DraftState | null
  active: boolean
  covered: boolean
  onInspect: (target: AttachmentPreviewTarget) => void
  notices: ReactNode
}) {
  const { sessions, projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const { scene, movement, strength } = useChosenScene(controller.source)
  const remote = useContext(RemoteSessionContext)
  const source = controller.source
  const { draftProjectId, selectionPending } = useSyncExternalStore(controller.frame.subscribe, controller.frame.read)
  const project = projects.find((row) => row.id === setup?.projectId)
  const external = source.externalSessions
  const choices = useMemo(() => {
    const names = new Map(projects.map((p) => [p.id, p.name]))
    return orderedSessions(sessions)
      .filter((row) => !row.archive)
      .map((row) => ({
        id: row.id,
        projectId: row.projectId,
        title: row.title,
        provider: row.provider,
        folder: (row.projectId && names.get(row.projectId)) || row.workspace
      }))
  }, [sessions, projects])
  const preferred = draftProjectId ? choices.find((row) => row.projectId === draftProjectId)?.id : choices[0]?.id
  const allowed = !!remote?.peer.online && remote.peer.scopes.includes('operate')
  const { failure, onSelect } = useRemoteLaunch(
    source,
    preferred,
    allowed && !setup && !selectionPending,
    draftProjectId
  )
  const folder = setup?.workspace || ''
  return (
    <NewSessionLaunch
      scene={scene}
      sceneMovement={movement}
      sceneStrength={strength}
      covered={covered}
      location={{ kind: 'folder', path: folder }}
      gitKnown={false}
      actions={
        <LaunchActions>
          {allowed && remote?.peer.scopes.includes('import') && project && external && setup ? (
            <LaunchImport
              key={setup.workModeRevision}
              external={external}
              project={project}
              setup={setup}
              profile={setup.provider}
              onOpen={controller.select}
            />
          ) : undefined}
        </LaunchActions>
      }
      place={
        <RemoteLaunchPicker
          label={folder}
          choices={choices}
          disabled={!allowed || !choices.length}
          onSelect={onSelect}
        />
      }
      composer={
        <ComposerPane
          controller={controller}
          autoFocus={active}
          providers={undefined}
          setup={setup}
          storageError={undefined}
          onInspect={onInspect}
          placeholder={newSessionPlaceholder}
        />
      }
      notice={
        <>
          {notices}
          {failure && <ActionErrorNotice error={failure} />}
        </>
      }
    />
  )
}
