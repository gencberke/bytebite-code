// Fixture support (pending proposal, GEN-289; not approved, nothing wired into the app): the
// floating composer wired to local state, as `ComposerDemo` wires today's, so typing, Send and
// Stop, the pickers and the queue respond in the gallery.
import { useState } from 'react'
import { providers } from '@/components/session-list/session-list-samples'
import { FloatingDock } from '@/components/session-view/floating-dock'
import { BranchPicker } from './branch-picker'
import { branches } from './branch-picker-samples'
import { branchSwitchBlockedReason, type BranchListView } from './branch-picker-view'
import { ComposerLocation } from './composer-location'
import { runtimeModes, sessionOptions, slashMenu } from './composer-samples'
import type {
  AttachmentView,
  ComposerCheckoutView,
  ComposerTurnState,
  ContextUsageView,
  QueuedMessageView,
  SessionOptionView,
  SkillPillView
} from './composer-view'
import { ContextUsageRing } from './context-usage-ring'
import { FloatingComposer } from './floating-composer'
import { ModelOptionsPicker } from './model-options-picker'
import { QueuedMessages } from './queued-messages'
import { RuntimeModePicker } from './runtime-mode-picker'
import { useDemoHarness } from './use-demo-harness'

/** The Session's place, as the detail card names it (`session-inspector-samples`). */
const workspace = '~/code/ledger-api'
const checkout: ComposerCheckoutView = { label: 'feat/idempotency', isWorktree: false, detached: false }
const branchList: BranchListView = {
  status: 'ready',
  branches: [{ name: checkout.label, current: true }, ...branches.map((branch) => ({ ...branch, current: false }))]
}

export type FloatingComposerDemoProps = {
  turn?: ComposerTurnState
  draft?: string
  canSteer?: boolean
  queued?: QueuedMessageView[]
  attachments?: AttachmentView[]
  skills?: SkillPillView[]
  usage?: ContextUsageView
  codex?: boolean
}

export function FloatingComposerDemo(props: FloatingComposerDemoProps) {
  const [turn, setTurn] = useState(props.turn ?? 'idle')
  const [draft, setDraft] = useState(props.draft ?? '')
  const [queued, setQueued] = useState(props.queued ?? [])
  const [attachments, setAttachments] = useState(props.attachments ?? [])
  const [skills, setSkills] = useState(props.skills ?? [])
  const [modeId, setModeId] = useState('ask')
  const [branchOpen, setBranchOpen] = useState(false)
  const [options, setOptions] = useState(sessionOptions)
  const choice = useDemoHarness({
    provider: props.codex ? providers.codex : providers.claude,
    instanceName: props.codex ? 'Work' : undefined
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
        draft={draft}
        onDraftChange={setDraft}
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
        locationControls={
          <ComposerLocation
            workspace={workspace}
            checkoutControl={
              <BranchPicker
                checkout={checkout}
                list={branchOpen ? branchList : undefined}
                open={branchOpen}
                onOpenChange={setBranchOpen}
                onPick={() => setBranchOpen(false)}
                disabledReason={working ? branchSwitchBlockedReason : undefined}
                onConfirm={() => setBranchOpen(false)}
              />
            }
          />
        }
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
          />
        }
        workMode={<RuntimeModePicker modes={runtimeModes} modeId={modeId} onModeChange={setModeId} />}
        context={props.usage ? <ContextUsageRing usage={props.usage} showPercentage /> : undefined}
      />
    </div>
  )
}
