// Fixture support: the empty session view wired to local state, so the pickers respond in the
// gallery. Screens wire it to the engine instead.
import { useState, type ReactNode, type RefObject } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import type { AttachmentView } from '@/components/composer/composer-view'
import { NewSessionLaunch, newSessionPlaceholder } from './new-session-launch'
import { instances, projectList } from './new-session-samples'
import type { LaunchLocationView, WorkspaceChoice } from './new-session-view'
import { ProjectPicker } from './project-picker'
import { WorkspacePicker } from './workspace-picker'

export type NewSessionDemoProps = {
  location: LaunchLocationView
  instanceId?: string
  open?: 'project' | 'provider' | 'workspace' | 'base-branch'
  workspace?: WorkspaceChoice
  art?: ReactNode
  backdrop?: (quiet: RefObject<HTMLElement | null>) => ReactNode
  draft?: string
  attachments?: AttachmentView[]
}

export function NewSessionDemo(props: NewSessionDemoProps) {
  const [location, setLocation] = useState(props.location)
  const [workspace, setWorkspace] = useState<WorkspaceChoice>(props.workspace ?? { kind: 'checkout' })

  return (
    <NewSessionLaunch
      location={location}
      art={props.art}
      backdrop={props.backdrop}
      composer={
        <ComposerDemo
          draft={props.draft}
          attachments={props.attachments}
          placeholder={newSessionPlaceholder}
          locationControls={
            <>
              <ProjectPicker
                projects={projectList}
                location={location}
                onProjectChange={(id) => {
                  const project = projectList.find((candidate) => candidate.id === id)
                  if (project)
                    setLocation({
                      kind: 'project',
                      project,
                      git: { branch: 'main', branches: ['main'], worktrees: [] }
                    })
                }}
                onChooseFolder={() => undefined}
                onAddProject={() => undefined}
                defaultOpen={props.open === 'project'}
              />
              {location.git ? (
                <WorkspacePicker
                  git={location.git}
                  choice={workspace}
                  onChoiceChange={setWorkspace}
                  defaultOpen={props.open === 'workspace' || props.open === 'base-branch' ? props.open : undefined}
                />
              ) : null}
            </>
          }
          instances={instances}
          instanceId={props.instanceId ?? 'claude'}
          open={props.open === 'provider' ? 'models' : undefined}
        />
      }
    />
  )
}
