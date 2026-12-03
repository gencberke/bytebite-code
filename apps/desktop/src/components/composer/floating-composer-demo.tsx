// Fixture support (pending proposal, GEN-289; not approved, nothing wired into the app): the
// floating composer wired to local state, as `ComposerDemo` wires today's, so typing, Send and
// Stop, the pickers and the queue respond in the gallery.
import { useState, type ComponentProps } from 'react'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import { providers } from '@/components/session-list/session-list-samples'
import { FloatingDock } from '@/components/session-view/floating-dock'
import { runtimeModes, sessionOptions, slashMenu } from './composer-samples'
import type {
  AttachmentView,
  ComposerTurnState,
  QueuedMessageView,
  SessionOptionView,
  SkillPillView
} from './composer-view'
import { FloatingComposer } from './floating-composer'
import { ModelOptionsPicker } from './model-options-picker'
import { QueuedMessages } from './queued-messages'
import { RuntimeModePicker } from './runtime-mode-picker'
import { useDemoHarness } from './use-demo-harness'

export type FloatingComposerDemoProps = {
  turn?: ComposerTurnState
  draft?: string
  canSteer?: boolean
  queued?: QueuedMessageView[]
  attachments?: AttachmentView[]
  skills?: SkillPillView[]
  codex?: boolean
  /** The work mode the Session starts in (`runtimeModes`). */
  modeId?: string
  /** New session: the harnesses the model picker offers. Without them the Session keeps its provider. */
  instances?: ProviderInstanceView[]
  instanceId?: string
  placeholder?: string
  /** Opens the work mode's menu or the model picker, for a fixture that shows it. */
  open?: 'modes' | 'models'
  /** The line under the card in today's shell: the folder and branch, and the context ring. */
  beneath?: ComponentProps<typeof FloatingComposer>['beneath']
}

export function FloatingComposerDemo(props: FloatingComposerDemoProps) {
  const [turn, setTurn] = useState(props.turn ?? 'idle')
  const [draft, setDraft] = useState(props.draft ?? '')
  const [queued, setQueued] = useState(props.queued ?? [])
  const [attachments, setAttachments] = useState(props.attachments ?? [])
  const [skills, setSkills] = useState(props.skills ?? [])
  const [modeId, setModeId] = useState(props.modeId ?? 'ask')
  const [options, setOptions] = useState(sessionOptions)
  const choice = useDemoHarness({
    provider: props.codex ? providers.codex : providers.claude,
    instanceName: props.codex ? 'Work' : undefined,
    instances: props.instances,
    instanceId: props.instanceId
  })
  const working = turn !== 'idle'

  const changeOption = (id: string, value: string | boolean) =>
    setOptions((current) =>
      current.map((option): SessionOptionView => {
        if (option.id !== id) return option
        return option.kind === 'select' ? { ...option, valueId: String(value) } : { ...option, value: Boolean(value) }
      })
    )

  return (
    <div className="flex flex-col gap-2">
      <FloatingDock>
        <QueuedMessages
          messages={queued}
          canSteer={props.canSteer ?? false}
          onSteer={(id) => setQueued((current) => current.filter((message) => message.id !== id))}
          onDelete={(id) => setQueued((current) => current.filter((message) => message.id !== id))}
        />
      </FloatingDock>
      <FloatingComposer
        beneath={props.beneath}
        draft={draft}
        onDraftChange={setDraft}
        placeholder={props.placeholder}
        turn={turn}
        sendMode={working ? 'queue' : 'send'}
        alternateMode={working && props.canSteer ? 'steer' : undefined}
        attachments={attachments}
        onAttach={() => undefined}
        onRemoveAttachment={(id) => setAttachments((current) => current.filter((attachment) => attachment.id !== id))}
        slashMenu={slashMenu}
        onChooseSlashItem={(item) => {
          if (item.kind === 'skill')
            setSkills((current) =>
              current.some((skill) => skill.id === item.id) ? current : [...current, { id: item.id, label: item.label }]
            )
        }}
        skills={skills}
        onRemoveSkill={(id) => setSkills((current) => current.filter((skill) => skill.id !== id))}
        onSend={(mode) => {
          if (mode === 'queue') setQueued((current) => [...current, { id: crypto.randomUUID(), text: draft }])
          if (mode === 'send') setTurn('working')
          setDraft('')
          setAttachments([])
          setSkills([])
        }}
        onStop={() => setTurn('stopping')}
        model={
          <ModelOptionsPicker
            provider={choice.provider}
            harness={choice.harness}
            models={choice.models}
            modelId={choice.modelId}
            effort={choice.effort}
            fast={choice.fast}
            options={options}
            onModelChange={choice.onModelChange}
            onEffortChange={choice.onEffortChange}
            onFastChange={choice.onFastChange}
            onOptionChange={changeOption}
            defaultOpen={props.open === 'models' ? 'models' : undefined}
            align="start"
          />
        }
        workMode={
          <RuntimeModePicker
            modes={runtimeModes}
            modeId={modeId}
            onModeChange={setModeId}
            iconOnly
            defaultOpen={props.open === 'modes'}
          />
        }
      />
    </div>
  )
}
