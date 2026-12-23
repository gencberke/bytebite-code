import { ComposerTray } from './composer-tray'
// Fixture support: the app's composer, the card (GEN-290), wired to local state, so typing, Send
// and Stop, the pickers and the queue respond in the gallery. Screens wire it to the engine instead.
// Every fixture that shows a composer uses this one, so a change to the card reaches them all.
import { useState, type ReactNode } from 'react'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import { providers } from '@/components/session-list/session-list-samples'
import { CardComposer } from './card-composer'
import { codexModels, runtimeModes, sessionOptions, slashMenu } from './composer-samples'
import {
  sessionOptionsFixedReason,
  type AttachmentView,
  type FileMentionsView,
  type ComposerTurnState,
  type QueuedMessageView,
  type SessionOptionView,
  type SkillPillView,
  type SlashMenuView
} from './composer-view'
import { ModelOptionsPicker } from './model-options-picker'
import { QueuedMessages } from './queued-messages'
import { RuntimeModePicker } from './runtime-mode-picker'
import { useDemoHarness } from './use-demo-harness'
import { cn } from '@/lib/class-names'

export type ComposerDemoProps = {
  turn?: ComposerTurnState
  draft?: string
  placeholder?: string
  /** New session: the harnesses the model picker offers. Without them the Session keeps its provider. */
  instances?: ProviderInstanceView[]
  instanceId?: string
  canSteer?: boolean
  queued?: QueuedMessageView[]
  initiallyCollapsedQueue?: boolean
  /** Pending (GEN-310): join a request and the live queue to the composer while either exists. */
  dockPreview?: { frame: string; tray: string }
  attachments?: AttachmentView[]
  skills?: SkillPillView[]
  codex?: boolean
  /** The work mode the Session starts in (`runtimeModes`). */
  modeId?: string
  showModeLabel?: boolean
  disabledReason?: string
  /** Opens the work mode's menu, the model picker or its effort panel, for a fixture that shows it. */
  open?: 'modes' | 'models' | 'effort'
  /** The `/` menu's rows and state, when not the samples. */
  slashMenu?: SlashMenuView
  fileMentions?: FileMentionsView
  /** Pending (GEN-74, variant C): the workspace picker in the foot. */
  place?: ReactNode
  /** Pending (GEN-67): what opens the draft's column (`Composer`'s `draftLead`). */
  draftLead?: ReactNode
  /** Pending (GEN-67): a tray on top of the card, above the queue's place. */
  tray?: ReactNode
}

export function ComposerDemo(props: ComposerDemoProps) {
  const [turn, setTurn] = useState(props.turn ?? 'idle')
  const [draft, setDraft] = useState(props.draft ?? '')
  const [queued, setQueued] = useState(props.queued ?? [])
  const [collapsed, setCollapsed] = useState(!!props.initiallyCollapsedQueue)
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

  const queue = (
    <QueuedMessages
      messages={queued}
      collapsed={collapsed}
      onCollapsedChange={setCollapsed}
      canSteer={props.canSteer ?? false}
      onSteer={(id) => setQueued((current) => current.filter((message) => message.id !== id))}
      onDelete={(id) => setQueued((current) => current.filter((message) => message.id !== id))}
    />
  )
  const dock = props.tray || queued.length ? props.dockPreview : undefined
  const tray = (
    <>
      {props.tray}
      {queue}
    </>
  )
  return (
    <div className={cn('flex flex-col', dock?.frame ?? 'gap-2')}>
      {dock ? <div className={dock.tray}>{tray}</div> : <ComposerTray>{tray}</ComposerTray>}
      <CardComposer
        sessionReferences
        draft={draft}
        onDraftChange={setDraft}
        placeholder={props.placeholder}
        turn={turn}
        sendMode={working ? 'queue' : 'send'}
        alternateMode={working && props.canSteer ? 'steer' : undefined}
        disabledReason={props.disabledReason}
        attachments={attachments}
        onAttach={() => undefined}
        onRemoveAttachment={(id) => setAttachments((current) => current.filter((attachment) => attachment.id !== id))}
        fileMentions={props.fileMentions}
        slashMenu={props.slashMenu ?? slashMenu}
        onChooseSlashItem={(item) => {
          if (item.kind === 'skill')
            setSkills((current) =>
              current.some((skill) => skill.id === item.id) ? current : [...current, { id: item.id, label: item.label }]
            )
        }}
        skills={skills}
        onRemoveSkill={(id) => setSkills((current) => current.filter((skill) => skill.id !== id))}
        draftLead={props.draftLead}
        onSend={(mode) => {
          if (mode === 'queue') setQueued((current) => [...current, { id: crypto.randomUUID(), text: draft }])
          if (mode === 'send') setTurn('working')
          setDraft('')
          setAttachments([])
          setSkills([])
        }}
        onStop={() => setTurn('stopping')}
        place={props.place}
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
            defaultOpen={props.open === 'models' || props.open === 'effort' ? props.open : undefined}
            align="start"
          />
        }
        workMode={
          <RuntimeModePicker
            modes={runtimeModes}
            modeId={modeId}
            onModeChange={setModeId}
            iconOnly={props.showModeLabel === false}
            defaultOpen={props.open === 'modes'}
          />
        }
      />
    </div>
  )
}

/** A started Codex Session's model chip, for a fixture whose subject is elsewhere: options fixed. */
export function FixedModelPicker() {
  return (
    <ModelOptionsPicker
      provider={providers.codex}
      models={codexModels}
      modelId="codex-large"
      effort={{ valueId: 'medium', defaultId: 'medium' }}
      options={[]}
      disabledReason={sessionOptionsFixedReason}
      onModelChange={() => {}}
      onEffortChange={() => {}}
      onFastChange={() => {}}
      onOptionChange={() => {}}
      align="start"
    />
  )
}
