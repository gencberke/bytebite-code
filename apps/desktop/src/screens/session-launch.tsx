import { LaunchActions } from '@/components/remote/environment'
import { useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { SessionSource } from '@/app-source/session-source'
import type { SessionController } from '@/app/session-controller'
import { ImportSession } from '@/components/session-list/import-session'
import { providerMark } from './provider-mapping'
import type { ExternalSessions } from '@/generated/contracts'
import type { ExternalSessionsView } from '@/components/session-list/external-sessions-view'
import { ProjectDefault } from '@/components/new-session/project-default'
import { projectModel, saveProjectModel } from '@/app/project-preferences'
import { LaunchConnectionNotice } from '@/components/new-session/launch-connection'
import { NewSessionLaunch, newSessionPlaceholder } from '@/components/new-session/new-session-launch'
import { workspaceLead } from '@/components/new-session/workspace-picker'
import { ProjectPicker } from '@/components/new-session/project-picker'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import type { DraftState } from '@/generated/contracts'
import { providerTarget, versionNoticeOf, type VersionWarnings } from './provider-target'
import { ComposerWorkspaceMenu, workspaceChoiceView } from './composer-workspace-menu'
import { ComposerPane } from './session-composer'
import { waitingSessions } from './session-commands'
import { useChosenScene } from './custom-scenes'
import { orderedProjects, orderedSessions, projectViews, recentFolders } from './session-list-mapping'

/** The New session draft: where it starts, with which provider, and its composer. */
export function LaunchPane({
  active = true,
  controller,
  providers,
  setup,
  workspace,
  workspaceChecked,
  covered,
  draftProjectId,
  notices,
  versionWarnings,
  onInspect
}: {
  active?: boolean
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState
  workspace: string
  workspaceChecked: boolean
  covered: boolean
  draftProjectId: string | null
  notices: ReactNode
  versionWarnings: VersionWarnings
  onInspect: (target: AttachmentPreviewTarget) => void
}) {
  const { sessions, projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const view = useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
  const { configure, chooseTarget, addProject } = controller
  const target = providerTarget(controller, providers, view.selected, view.control?.summary, setup)
  const versionNotice = versionNoticeOf(controller, target, versionWarnings)
  const error = view.error
  const { allProjects, views } = useMemo(() => {
    const allProjects = orderedProjects(projects)
    return { allProjects, views: projectViews(allProjects) }
  }, [projects])
  const currentProject = views.find((project) => project.id === draftProjectId)
  const workspaceSource = controller.source.workspaces
  const managed = workspaceSource !== undefined && !workspaceSource.fixtureFolder
  const folders = useMemo(() => (managed ? undefined : recentFolders(orderedSessions(sessions))), [managed, sessions])
  const managedDraft = managed && !currentProject && workspace === workspaceSource.managedWorkspace
  const location = currentProject
    ? { kind: 'project' as const, project: currentProject }
    : {
        kind: 'folder' as const,
        path: workspace,
        managed: managedDraft
      }
  const waiting = waitingSessions(controller)
  const external = controller.source.externalSessions
  const { scene, movement, strength } = useChosenScene(controller.source)
  return (
    <NewSessionLaunch
      scene={scene}
      sceneMovement={movement}
      sceneStrength={strength}
      waiting={{ count: waiting.length, onOpen: () => void controller.select(waiting[0]?.id) }}
      actions={
        <LaunchActions>
          {currentProject &&
          providers &&
          external &&
          workspaceChecked &&
          setup.projectId === currentProject.id &&
          (setup.provider === 'Claude' || setup.provider === 'Codex') ? (
            <LaunchImport
              key={JSON.stringify([currentProject.id, setup.providerInstance, target.instance?.profile?.revision])}
              external={external}
              project={{ id: currentProject.id, root: currentProject.root ?? currentProject.name }}
              setup={setup}
              profile={target.instance?.name ?? setup.provider}
              onOpen={controller.select}
            />
          ) : undefined}
        </LaunchActions>
      }
      location={location}
      gitKnown={false}
      covered={covered}
      place={
        <ProjectPicker
          projects={views}
          location={location}
          managed={managed}
          onProjectChange={(id) => {
            const project = allProjects.find((candidate) => candidate.id === id)
            if (project) void chooseTarget(project.root, id)
          }}
          recentFolders={folders}
          onRecentFolder={(path) => {
            void chooseTarget(path, null)
          }}
          onChooseFolder={() =>
            managed ? void chooseTarget(workspaceSource.managedWorkspace, null) : void controller.chooseFolder()
          }
          onAddProject={() => {
            void addProject()
          }}
        />
      }
      checkout={
        setup.checkout ? (
          <ComposerWorkspaceMenu controller={controller} setup={setup} checkout={setup.checkout} />
        ) : undefined
      }
      checkoutLead={workspaceLead(workspaceChoiceView(setup.workspaceChoice ?? undefined))}
      composer={
        <ComposerPane
          autoFocus={active}
          controller={controller}
          providers={providers}
          setup={setup}
          storageError={undefined}
          onInspect={onInspect}
          placeholder={newSessionPlaceholder}
          projectDefault={
            currentProject && providers ? (
              <ProjectDefault
                key={currentProject.id}
                readSaved={() => projectModel(currentProject.id)}
                current={
                  setup.selection && !setup.checking && !setup.error && setup.projectId === currentProject.id
                    ? { instance: setup.providerInstance, model: setup.selection.model }
                    : undefined
                }
                onSave={(choice) => {
                  const saved = saveProjectModel(currentProject.id, choice)
                  if (!saved) controller.setError('Could not save the project default.')
                  else if (!workspaceChecked || setup.error) void chooseTarget(currentProject.root!, currentProject.id)
                  return saved
                }}
              />
            ) : undefined
          }
        />
      }
      notice={
        <>
          {notices}
          <LaunchConnectionNotice
            provider={setup.provider}
            none={providers?.instances.length === 0}
            checking={setup.checking}
            error={
              // A draft whose provider was removed moves to another one by itself (GEN-352).
              (providers?.instances.length && !target.instance) ||
              (versionNotice && setup.error === target.compatibilityMessage)
                ? undefined
                : (setup.error ?? undefined)
            }
            onRefresh={() =>
              controller.source.providers && providers && workspaceChecked && workspace === setup.workspace
                ? void controller.workAction(() =>
                    controller.source.providers!.recheck(providers.selectedId, controller.commandId())
                  )
                : void configure()
            }
            onOpenSettings={
              // Only a provider's own failure; a folder the draft cannot use is fixed where it is chosen.
              controller.source.providers &&
              (providers?.instances.length === 0 ||
                ['signed-out', 'missing', 'failed'].includes(target.instance?.status ?? ''))
                ? () => versionWarnings.openProviderSettings('[data-slot="provider-setup"] button:last-child')
                : undefined
            }
          />
          {error ? <ActionErrorNotice error={error} onDismiss={controller.dismissError} /> : null}
          {versionNotice}
        </>
      }
    />
  )
}

export function LaunchImport({
  external,
  project,
  setup,
  profile,
  onOpen
}: {
  external: NonNullable<SessionSource['externalSessions']>
  project: { id: string; root: string }
  setup: DraftState
  profile: string
  onOpen: (id: string) => Promise<void>
}) {
  return (
    <ImportSession
      preview={async () => importPreview(await external.preview(project.id, setup.providerInstance))}
      importSession={(revision) => external.importSession(project.id, setup.providerInstance, revision)}
      project={project.root}
      profile={profile}
      provider={providerMark(setup.provider)}
      onOpen={onOpen}
    />
  )
}

function importPreview(result: ExternalSessions): Pick<ExternalSessionsView, 'history'> & { notice: string } {
  const notice = [
    result.partial ? 'Only part of the history could be checked.' : null,
    result.duplicates ? result.duplicates + ' already imported or duplicate.' : null,
    result.skipped ? result.skipped + ' skipped.' : null
  ]
    .filter(Boolean)
    .join(' ')
  const history: ExternalSessionsView['history'] = result.entries.length
    ? {
        kind: 'recent',
        conversations: result.entries.map((entry) => ({
          id: entry.revision,
          title: entry.title,
          age: new Date(entry.modifiedMs).toLocaleString(),
          messageCount: entry.messages + entry.omitted,
          omittedCount: entry.omitted,
          availability: 'available',
          readOnly: !entry.resumable
        }))
      }
    : { kind: 'empty' }
  return { notice, history }
}
