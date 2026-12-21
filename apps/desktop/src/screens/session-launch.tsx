import { useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { SessionController } from '@/app/session-controller'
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
import { orderedProjects, orderedSessions, projectViews, recentFolders } from './session-list-mapping'

/** The New session draft: where it starts, with which provider, and its composer. */
export function LaunchPane({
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
  return (
    <NewSessionLaunch
      waiting={{ count: waiting.length, onOpen: () => void controller.select(waiting[0]?.id) }}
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
          controller={controller}
          providers={providers}
          setup={setup}
          storageError={undefined}
          onInspect={onInspect}
          placeholder={newSessionPlaceholder}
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
            onOpenSettings={
              // Only a provider's own failure; a folder the draft cannot use is fixed where it is chosen.
              controller.source.providers && ['signed-out', 'missing', 'failed'].includes(target.instance?.status ?? '')
                ? () => versionWarnings.openProviderSettings('[data-slot="provider-setup"] button:last-child')
                : undefined
            }
          />
          {error ? <ActionErrorNotice error={error} /> : null}
          {versionNotice}
        </>
      }
    />
  )
}
