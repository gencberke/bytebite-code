// Design (approved 2026-11-21, not yet adopted): the New session canvas with the pill composer.
// The launch choices move into the composer's capsules: where on the left (project, workspace),
// how on the right (provider, access, model and effort). A greeting sits above, the Turn
// hammerhead above it, over the glow. Not wired to the engine.
import { CircleAlert } from 'lucide-react'
import { useState, type CSSProperties } from 'react'
import { hammerheadTurn } from '@/components/brand/hammerhead-sketches'
import { PillRunControls } from '@/components/composer/pill-composer-demo'
import { PillComposer } from '@/components/composer/pill-composer'
import { instances, projectList } from './new-session-samples'
import type { LaunchLocationView, WorkspaceChoice } from './new-session-view'
import { ProjectPicker } from './project-picker'
import { ProviderInstancePicker } from './provider-instance-picker'
import { WorkspacePicker } from './workspace-picker'

type PillNewSessionProps = {
  location: LaunchLocationView
  instanceId?: string
}

export function PillNewSession(props: PillNewSessionProps) {
  const [location, setLocation] = useState(props.location)
  const [instanceId, setInstanceId] = useState(props.instanceId ?? 'claude')
  const [workspace, setWorkspace] = useState<WorkspaceChoice>({ kind: 'checkout' })
  const instance = instances.find((candidate) => candidate.id === instanceId) ?? instances[0]!

  return (
    <div
      data-slot="new-session"
      className="relative isolate flex min-h-0 flex-1 flex-col overflow-y-auto px-3 text-chat-foreground"
    >
      <Glow />
      {/* Wider than the conversation column: five launch choices share the row under the bar. */}
      <div className="mx-auto flex w-full max-w-4xl flex-1 flex-col justify-center gap-8 pt-12 pb-24">
        <pre
          aria-hidden="true"
          data-size="hero"
          className="ascii-art -mb-2 self-center"
          // Stronger ink than today's hero (10-14%), so the shark holds its own over the glow's dots.
          style={{ ['--ascii-ink' as string]: '30%' }}
        >
          {hammerheadTurn}
        </pre>
        <div className="flex flex-col items-center gap-1 text-center">
          <p className="text-sm text-chat-foreground-faint">Welcome back</p>
          <h1 className="text-title font-medium text-chat-foreground-strong">What should we work on?</h1>
        </div>
        <div className="flex flex-col gap-2">
          <PillComposer
            autoFocus
            placeholder="Describe a task or ask a question"
            leading={
              <>
                <ProjectPicker
                  projects={projectList}
                  location={location}
                  onProjectChange={(id) => {
                    const project = projectList.find((candidate) => candidate.id === id)
                    if (project)
                      setLocation({ kind: 'project', project, git: { branch: 'main', branches: ['main'], worktrees: [] } })
                  }}
                  onChooseFolder={() => undefined}
                  onAddProject={() => undefined}
                />
                {location.git ? (
                  <WorkspacePicker git={location.git} choice={workspace} onChoiceChange={setWorkspace} />
                ) : null}
              </>
            }
            trailing={
              <PillRunControls
                key={instanceId}
                provider={instance.provider}
                instanceName={instance.name}
                before={
                  <ProviderInstancePicker instances={instances} instanceId={instanceId} onInstanceChange={setInstanceId} />
                }
              />
            }
          />
          {location.git ? null : (
            <p className="flex items-center gap-1.5 px-4 text-xs text-chat-foreground-faint">
              <CircleAlert className="size-3.5 shrink-0" />
              This folder is not a Git repository, so turn changes and revert are unavailable.
            </p>
          )}
        </div>
      </div>
    </div>
  )
}

/**
 * The glow and dot texture from the Capy appearance study (removed in 61b7246), inked in the text
 * color: a soft light from the top right over a 6px dot grid, both fading out toward the middle.
 * Adopting it makes this a recipe in main.css.
 */
const glow: CSSProperties = {
  backgroundImage: [
    'radial-gradient(ellipse at 76% 7%, color-mix(in srgb, var(--chat-source-foreground) 7%, transparent), transparent 62%)',
    'radial-gradient(circle at 1px 1px, color-mix(in srgb, var(--chat-source-foreground) 16%, transparent) 1px, transparent 1.4px)'
  ].join(', '),
  backgroundSize: '100% 100%, 6px 6px',
  maskImage: 'radial-gradient(ellipse 72% 64% at 78% -2%, black 12%, transparent 96%)',
  WebkitMaskImage: 'radial-gradient(ellipse 72% 64% at 78% -2%, black 12%, transparent 96%)'
}

function Glow() {
  return <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10" style={glow} />
}
