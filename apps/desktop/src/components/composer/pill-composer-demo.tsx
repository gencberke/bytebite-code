// Fixture support for the pill composer design: the existing access, model and effort
// pickers wired to local state, so their menus respond in the gallery.
import { BranchIcon, FolderGit2Icon, FolderIcon } from '@/components/ui/icons'
import { useState } from 'react'
import { providers } from '@/components/session-list/session-list-samples'
import type { ProviderView } from '@/components/session-list/session-list-view'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import { runtimeModes, sessionOptions } from './composer-samples'
import type { ComposerTurnState, ContextUsageView, SessionOptionView } from './composer-view'
import { ModelOptionsPicker } from './model-options-picker'
import { ContextChip, InfoChip, PillComposer } from './pill-composer'
import { RuntimeModePicker } from './runtime-mode-picker'
import { useDemoHarness } from './use-demo-harness'

/** Access and the model picker with its harness rail and effort step, as they work in the composer. */
export function PillRunControls({
  provider = providers.claude,
  instanceName,
  usage,
  instances,
  instanceId
}: {
  provider?: ProviderView
  instanceName?: string
  usage?: ContextUsageView
  /** New session: the harnesses the picker offers. Without them the session keeps `provider`. */
  instances?: ProviderInstanceView[]
  instanceId?: string
}) {
  const choice = useDemoHarness({ provider, instanceName, instances, instanceId })
  const [modeId, setModeId] = useState('ask')
  const [options, setOptions] = useState(sessionOptions)

  const changeOption = (id: string, value: string | boolean) =>
    setOptions((current) =>
      current.map((option): SessionOptionView => {
        if (option.id !== id) return option
        return option.kind === 'select' ? { ...option, valueId: String(value) } : { ...option, value: Boolean(value) }
      })
    )

  return (
    <>
      <RuntimeModePicker modes={runtimeModes} modeId={modeId} onModeChange={setModeId} />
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
      {usage ? <ContextChip usage={usage} /> : null}
    </>
  )
}

/** The composer inside a running session: where it works on the left, how it runs on the right. */
export function PillSessionComposer({
  turn,
  draft,
  usage,
  project = 'sphyrna-v2',
  branch = 'main',
  worktree
}: {
  turn?: ComposerTurnState
  draft?: string
  usage: ContextUsageView
  project?: string
  branch?: string
  worktree?: boolean
}) {
  return (
    <PillComposer
      turn={turn}
      draft={draft}
      leading={
        <>
          <InfoChip icon={<FolderIcon />} label={project} />
          <InfoChip icon={worktree ? <FolderGit2Icon /> : <BranchIcon />} label={branch} />
        </>
      }
      trailing={<PillRunControls usage={usage} />}
    />
  )
}
