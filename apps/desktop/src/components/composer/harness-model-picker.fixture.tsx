// Design (pending owner choice, 2026-11-21): three ways to pick the harness inside the model
// picker. Each shows a New session (any harness) and a started session (its harness is fixed).
import { useState, type ReactNode } from 'react'
import { providers } from '@/components/session-list/session-list-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { claudeModels, codexModels, contextUsage, runtimeModes } from './composer-samples'
import { ContextUsageRing } from './context-usage-ring'
import { HarnessModelChip, HarnessModelPanel, type HarnessLayout, type HarnessView } from './harness-model-picker'
import { InteractionModeToggle } from './interaction-mode-toggle'
import { RuntimeModePicker } from './runtime-mode-picker'

const harnesses: HarnessView[] = [
  { id: 'claude', provider: providers.claude, models: claudeModels },
  { id: 'codex-personal', provider: providers.codex, name: 'Personal', models: codexModels },
  {
    id: 'codex-work',
    provider: providers.codex,
    name: 'Work',
    unavailableReason: 'Not signed in. Sign in with the Codex CLI, then try again.',
    models: codexModels
  }
]

/** The panel opens above the run controls, right-aligned with the model chip, as the popover would. */
function PickerState({ layout, locked, title }: { layout: HarnessLayout; locked?: boolean; title: string }) {
  const [harnessId, setHarnessId] = useState('claude')
  const harness = harnesses.find((candidate) => candidate.id === harnessId)!
  const [modelId, setModelId] = useState(harness.models[0]!.id)
  const model = harness.models.find((candidate) => candidate.id === modelId) ?? harness.models[0]!
  return (
    <section className="flex flex-col items-end gap-2">
      <h3 className="self-start px-2 text-xs text-chat-foreground-faint">{title}</h3>
      <HarnessModelPanel
        layout={layout}
        harnesses={harnesses}
        harnessId={harnessId}
        modelId={model.id}
        locked={locked}
        onHarnessChange={(id) => {
          setHarnessId(id)
          setModelId(harnesses.find((candidate) => candidate.id === id)!.models[0]!.id)
        }}
        onModelChange={(id, next) => {
          setHarnessId(id)
          setModelId(next)
        }}
      />
      <div className="flex items-start gap-2">
        <div className="composer-capsule">
          <RuntimeModePicker modes={runtimeModes} modeId="auto" onModeChange={() => {}} />
          <InteractionModeToggle planning={false} onPlanningChange={() => {}} />
        </div>
        <div className="composer-capsule">
          <HarnessModelChip harness={harness} model={model.label} effort="Medium" />
          {locked ? <ContextUsageRing usage={contextUsage} showPercentage /> : null}
        </div>
      </div>
    </section>
  )
}

function Frame({ children }: { children: ReactNode }) {
  return <div className="flex w-280 items-end justify-around gap-8 bg-chat-canvas px-6 py-8 text-chat-foreground">{children}</div>
}

function Option({ layout }: { layout: HarnessLayout }) {
  return (
    <Frame>
      <PickerState layout={layout} title="New session: every harness" />
      <PickerState layout={layout} locked title="Started session: harness fixed" />
    </Frame>
  )
}

/** A: a named harness column on the left, the chosen harness's models on the right. */
export const optionANamedRail = defineFixture({ render: () => <Option layout="rail" /> })

/** B: a strip of provider marks on the left; in a started session only its own mark remains. */
export const optionBIconRail = defineFixture({ render: () => <Option layout="icon-rail" /> })

/** C: one list grouped by harness; in a started session the other harnesses fold to a locked line. */
export const optionCGroupedList = defineFixture({ render: () => <Option layout="grouped" /> })
