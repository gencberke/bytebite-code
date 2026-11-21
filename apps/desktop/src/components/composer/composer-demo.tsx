// Fixture support: a composer wired to local state, so typing, pickers and the queue respond
// in the gallery. Screens wire the real composer to the engine instead.
import { useState, type ReactNode } from 'react'
import { providers } from '@/components/session-list/session-list-samples'
import { Composer } from './composer'
import { claudeModels, codexModels, runtimeModes, sessionOptions, slashMenu } from './composer-samples'
import type {
  AttachmentView,
  ComposerTurnState,
  ContextUsageView,
  ModelView,
  QueuedMessageView,
  SessionOptionView,
  SkillPillView
} from './composer-view'
import { ContextUsageRing } from './context-usage-ring'
import { InteractionModeToggle } from './interaction-mode-toggle'
import { ModelOptionsPicker } from './model-options-picker'
import { QueuedMessages } from './queued-messages'
import { RuntimeModePicker } from './runtime-mode-picker'

export type ComposerDemoProps = {
  turn?: ComposerTurnState
  draft?: string
  placeholder?: string
  locationControls?: ReactNode
  providerControl?: ReactNode
  canSteer?: boolean
  queued?: QueuedMessageView[]
  attachments?: AttachmentView[]
  modeId?: string
  planning?: boolean
  usage?: ContextUsageView
  disabledReason?: string
  open?: 'modes' | 'models' | 'effort' | 'context'
  codex?: boolean
  skills?: SkillPillView[]
  /** Skills still loading from the provider. */
  loadingSkills?: boolean
}

export function ComposerDemo(props: ComposerDemoProps) {
  const [turn, setTurn] = useState(props.turn ?? 'idle')
  const [draft, setDraft] = useState(props.draft ?? '')
  const [queued, setQueued] = useState(props.queued ?? [])
  const [attachments, setAttachments] = useState(props.attachments ?? [])
  const [modeId, setModeId] = useState(props.modeId ?? 'ask')
  const [planning, setPlanning] = useState(props.planning ?? false)
  const models: ModelView[] = props.codex ? codexModels : claudeModels
  const [modelId, setModelId] = useState(models[0]?.id ?? '')
  const [effortId, setEffortId] = useState(props.codex ? 'medium' : 'high')
  const [fast, setFast] = useState(!props.codex)
  const [options, setOptions] = useState(sessionOptions)
  const [skills, setSkills] = useState(props.skills ?? [])
  const model = models.find((candidate) => candidate.id === modelId)
  const defaultEffortId =
    model?.effortLevels?.find((level) => level.id === 'high')?.id ?? model?.effortLevels?.at(-1)?.id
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
      <QueuedMessages
        messages={queued}
        canSteer={props.canSteer ?? false}
        onSteer={(id) => setQueued((current) => current.filter((message) => message.id !== id))}
        onDelete={(id) => setQueued((current) => current.filter((message) => message.id !== id))}
      />
      <Composer
        draft={draft}
        placeholder={props.placeholder}
        locationControls={props.locationControls}
        providerControl={props.providerControl}
        onDraftChange={setDraft}
        turn={turn}
        sendMode={working ? 'queue' : 'send'}
        alternateMode={working && props.canSteer ? 'steer' : undefined}
        disabledReason={props.disabledReason}
        attachments={attachments}
        onAttach={() => undefined}
        onRemoveAttachment={(id) => setAttachments((current) => current.filter((attachment) => attachment.id !== id))}
        slashMenu={
          props.loadingSkills
            ? { items: slashMenu.items.filter((item) => item.kind === 'command'), loadingSkills: true }
            : slashMenu
        }
        onChooseSlashItem={(item) => {
          if (item.kind === 'skill')
            setSkills((current) =>
              current.some((skill) => skill.id === item.id) ? current : [...current, { id: item.id, label: item.label }]
            )
          if (item.id === 'plan') setPlanning(true)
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
        leadingControls={
          <>
            <RuntimeModePicker
              modes={runtimeModes}
              modeId={modeId}
              onModeChange={setModeId}
              defaultOpen={props.open === 'modes'}
            />
            <InteractionModeToggle planning={planning} onPlanningChange={setPlanning} shortcut="toggle-plan-mode" />
          </>
        }
        trailingControls={
          <>
            <ModelOptionsPicker
              provider={props.codex ? providers.codex : providers.claude}
              instanceName={props.codex ? 'Work' : undefined}
              models={models}
              modelId={modelId}
              effort={defaultEffortId ? { valueId: effortId, defaultId: defaultEffortId } : undefined}
              fast={{ enabled: fast }}
              options={options}
              onModelChange={(id) => {
                setModelId(id)
                const levels = models.find((candidate) => candidate.id === id)?.effortLevels ?? []
                if (!levels.some((level) => level.id === effortId)) setEffortId(levels.at(-1)?.id ?? '')
              }}
              onEffortChange={setEffortId}
              onFastChange={setFast}
              onOptionChange={changeOption}
              defaultOpen={props.open === 'models' || props.open === 'effort' ? props.open : undefined}
            />
            {props.usage ? (
              <ContextUsageRing usage={props.usage} showPercentage defaultOpen={props.open === 'context'} />
            ) : null}
          </>
        }
      />
    </div>
  )
}
