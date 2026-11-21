import { useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { SessionController } from '@/app/session-controller'
import { LaunchConnectionNotice } from '@/components/new-session/launch-connection'
import { NewSessionLaunch, newSessionPlaceholder } from '@/components/new-session/new-session-launch'
import { ProjectPicker } from '@/components/new-session/project-picker'
import { ProviderInstancePicker } from '@/components/new-session/provider-instance-picker'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import type { DraftState } from '@/generated/contracts'
import { providerChoice } from './provider-mapping'
import { providerTarget, versionNoticeOf, type VersionWarnings } from './provider-target'
import { ComposerPane } from './session-composer'
import { orderedProjects, orderedSessions, projectViews, recentFolders } from './session-list-mapping'

/** Legacy sources without the provider projection expose the original default. */
const codexInstance = { id: 'default', provider: { name: 'Codex', mark: 'codex' as const } }

/** The New session draft: where it starts, with which provider, and its composer. */
export function LaunchPane({
  controller,
  providers,
  setup,
  workspace,
  workspaceChecked,
  draftProjectId,
  notices,
  versionWarnings,
  shortcutsEnabled,
  onInspect
}: {
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState
  workspace: string
  workspaceChecked: boolean
  draftProjectId: string | null
  notices: ReactNode
  versionWarnings: VersionWarnings
  shortcutsEnabled: boolean
  onInspect: (target: AttachmentPreviewTarget) => void
}) {
  const { sessions, projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const view = useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
  const { configure, chooseTarget, addProject } = controller
  const target = providerTarget(controller, providers, view.selected, view.control?.summary, setup)
  const versionNotice = versionNoticeOf(controller, target, versionWarnings)
  const error = view.error
  const allSessions = orderedSessions(sessions)
  const { allProjects, views } = useMemo(() => {
    const allProjects = orderedProjects(projects)
    return { allProjects, views: projectViews(allProjects) }
  }, [projects])
  const currentProject = views.find((project) => project.id === draftProjectId)
  const workspaceSource = controller.source.workspaces
  const managed = workspaceSource !== undefined && !workspaceSource.fixtureFolder
  const managedDraft = managed && !currentProject && workspace === workspaceSource.managedWorkspace
  const location = currentProject
    ? { kind: 'project' as const, project: currentProject }
    : {
        kind: 'folder' as const,
        path: workspace,
        managed: managedDraft
      }
  return (
    <NewSessionLaunch
      location={location}
      gitKnown={false}
      composer={
        <ComposerPane
          controller={controller}
          providers={providers}
          setup={setup}
          storageError={undefined}
          shortcutsEnabled={shortcutsEnabled}
          onInspect={onInspect}
          placeholder={newSessionPlaceholder}
          locationControls={
            <ProjectPicker
              projects={views}
              location={location}
              managed={managed}
              onProjectChange={(id) => {
                const project = allProjects.find((candidate) => candidate.id === id)
                if (project) void chooseTarget(project.root, id)
              }}
              recentFolders={!managed ? recentFolders(allSessions) : undefined}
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
          providerControl={
            <ProviderInstancePicker
              instances={
                providers && controller.source.providers
                  ? providers.instances.map((entry) => providerChoice(entry, controller.source.providers!))
                  : [codexInstance]
              }
              instanceId={providers?.selectedId ?? codexInstance.id}
              onInstanceChange={(id) => {
                if (controller.source.providers)
                  void controller.workAction(() => controller.source.providers!.select(id, controller.commandId()))
              }}
            />
          }
        />
      }
      notice={
        <>
          {notices}
          <LaunchConnectionNotice
            provider={setup.provider}
            checking={setup.checking}
            error={
              versionNotice && setup.error === target.compatibilityMessage ? undefined : (setup.error ?? undefined)
            }
            onRefresh={() =>
              controller.source.providers && providers && workspaceChecked && workspace === setup.workspace
                ? void controller.workAction(() =>
                    controller.source.providers!.recheck(providers.selectedId, controller.commandId())
                  )
                : void configure()
            }
          />
          {error ? <ActionErrorNotice error={error} /> : null}
          {versionNotice}
        </>
      }
    />
  )
}
