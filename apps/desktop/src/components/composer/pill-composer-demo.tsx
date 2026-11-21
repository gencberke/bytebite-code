// Fixture support for the pill composer design: the existing access, model and effort
// pickers wired to local state, so their menus respond in the gallery.
import { FolderClosed, FolderGit2, GitBranch } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { providers } from '@/components/session-list/session-list-samples'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { claudeModels, codexModels, runtimeModes, sessionOptions } from './composer-samples'
import type { ComposerTurnState, ContextUsageView, SessionOptionView } from './composer-view'
import { ModelOptionsPicker } from './model-options-picker'
import { ContextChip, InfoChip, PillComposer } from './pill-composer'
import { RuntimeModePicker } from './runtime-mode-picker'

/** Access and the model picker with its effort step, as they work in the current composer. */
export function PillRunControls({
  provider = providers.claude,
  instanceName,
  usage,
  before
}: {
  provider?: ProviderView
  instanceName?: string
  usage?: ContextUsageView
  /** Chips placed before the access picker, such as the provider on New session. */
  before?: ReactNode
}) {
  const codex = provider.mark === 'codex'
  const models = codex ? codexModels : claudeModels
  const [modeId, setModeId] = useState('ask')
  const [modelId, setModelId] = useState(models[0]?.id ?? '')
  const [effortId, setEffortId] = useState(codex ? 'medium' : 'high')
  const [fast, setFast] = useState(!codex)
  const [options, setOptions] = useState(sessionOptions)
  const model = models.find((candidate) => candidate.id === modelId)
  const defaultEffortId =
    model?.effortLevels?.find((level) => level.id === 'high')?.id ?? model?.effortLevels?.at(-1)?.id

  const changeOption = (id: string, value: string | boolean) =>
    setOptions((current) =>
      current.map((option): SessionOptionView => {
        if (option.id !== id) return option
        return option.kind === 'select' ? { ...option, valueId: String(value) } : { ...option, value: Boolean(value) }
      })
    )

  return (
    <>
      {before}
      <RuntimeModePicker modes={runtimeModes} modeId={modeId} onModeChange={setModeId} />
      <ModelOptionsPicker
        provider={provider}
        instanceName={instanceName}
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
          <InfoChip icon={<FolderClosed />} label={project} />
          <InfoChip icon={worktree ? <FolderGit2 /> : <GitBranch />} label={branch} />
        </>
      }
      trailing={<PillRunControls usage={usage} />}
    />
  )
}
