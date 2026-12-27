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
import { ImportSession } from '@/components/session-list/import-session'
import { providerMark } from './provider-mapping'
import { importPreview } from './session-launch'
import { ComposerPane } from './session-composer'
import { listedSessions, orderedSessions } from './session-list-mapping'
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
  const { scene, movement, strength, behindText } = useChosenScene(controller.source)
  const remote = useContext(RemoteSessionContext)
  const source = controller.source
  const { connected, selectionPending } = useSyncExternalStore(controller.frame.subscribe, controller.frame.read)
  const project = projects.find((row) => row.id === setup?.projectId)
  const external = source.externalSessions
  const choices = useMemo(() => {
    const names = new Map(projects.map((p) => [p.id, p.name]))
    return orderedSessions(listedSessions(sessions.filter((row) => !row.archive))).map((row) => ({
      id: row.id,
      projectId: row.projectId,
      title: row.title,
      provider: row.provider,
      folder: (row.projectId && names.get(row.projectId)) || row.workspace
    }))
  }, [sessions, projects])
  const allowed = !!remote?.peer.online && remote.peer.scopes.includes('operate')
  const { failure, onSelect } = useRemoteLaunch(
    controller,
    active && !covered && connected && allowed && !setup && !selectionPending && choices.length > 0
  )
  const folder = setup?.workspace || ''
  return (
    <NewSessionLaunch
      scene={scene}
      sceneMovement={movement}
      sceneStrength={strength}
      sceneBehindText={behindText}
      covered={covered}
      location={{ kind: 'folder', path: folder }}
      gitKnown={false}
      actions={
        <LaunchActions>
          {allowed && remote?.peer.scopes.includes('import') && project && external && setup ? (
            <ImportSession
              key={setup.workModeRevision}
              sources={[{ id: setup.providerInstance, name: setup.provider, provider: providerMark(setup.provider) }]}
              preview={async (instance) => importPreview(await external.preview(project.id, instance))}
              importSession={(instance, revision) => external.importSession(project.id, instance, revision)}
              project={project.root ?? project.name}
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
