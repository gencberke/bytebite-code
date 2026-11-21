// Fixture support: the empty session view wired to local state, so the pickers respond in the
// gallery. Screens wire it to the engine instead.
import { useState } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { NewSessionLaunch, newSessionPlaceholder } from './new-session-launch'
import { instances, projectList } from './new-session-samples'
import type { LaunchLocationView, WorkspaceChoice } from './new-session-view'
import { ProjectPicker } from './project-picker'
import { ProviderInstancePicker } from './provider-instance-picker'
import { WorkspacePicker } from './workspace-picker'

export type NewSessionDemoProps = {
  location: LaunchLocationView
  instanceId?: string
  open?: 'project' | 'provider' | 'workspace' | 'base-branch'
  workspace?: WorkspaceChoice
}

export function NewSessionDemo(props: NewSessionDemoProps) {
  const [location, setLocation] = useState(props.location)
  const [instanceId, setInstanceId] = useState(props.instanceId ?? 'claude')
  const [workspace, setWorkspace] = useState<WorkspaceChoice>(props.workspace ?? { kind: 'checkout' })
  const codex = instances.find((instance) => instance.id === instanceId)?.provider.mark === 'codex'

  return (
    <NewSessionLaunch
      location={location}
      composer={
        <ComposerDemo
          key={instanceId}
          codex={codex}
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
          providerControl={
            <ProviderInstancePicker
              instances={instances}
              instanceId={instanceId}
              onInstanceChange={setInstanceId}
              defaultOpen={props.open === 'provider'}
            />
          }
        />
      }
    />
  )
}
