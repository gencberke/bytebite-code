// Fixture support: the harness, model and effort the model picker shows, wired to local state.
import { useState } from 'react'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { claudeModels, codexModels, openCodeModels } from './composer-samples'
import type { HarnessChoice } from './harness-rail'

const modelsOf = (provider: ProviderView) =>
  provider.mark === 'codex' ? codexModels : provider.mark === 'opencode' ? openCodeModels : claudeModels
const effortOf = (provider: ProviderView) => (provider.mark === 'codex' ? 'medium' : 'high')

/**
 * With `instances`, New session: any harness can be picked and picking one opens on its first
 * model. Without, a started session that keeps `provider` (D-6).
 */
export function useDemoHarness({
  provider,
  instanceName,
  instances,
  instanceId
}: {
  provider: ProviderView
  instanceName?: string
  instances?: ProviderInstanceView[]
  instanceId?: string
}) {
  const choices = instances ?? [{ id: 'session', provider, name: instanceName }]
  const [currentId, setCurrentId] = useState(instanceId ?? choices[0]!.id)
  const current = choices.find((choice) => choice.id === currentId) ?? choices[0]!
  const models = modelsOf(current.provider)
  const [modelId, setModelId] = useState(models[0]?.id ?? '')
  const [effortId, setEffortId] = useState(effortOf(current.provider))
  const [fast, setFast] = useState(current.provider.mark !== 'codex')
  const model = models.find((candidate) => candidate.id === modelId)
  const defaultEffortId =
    model?.effortLevels?.find((level) => level.id === 'high')?.id ?? model?.effortLevels?.at(-1)?.id

  const harness: HarnessChoice = {
    instances: choices,
    instanceId: current.id,
    onChange: instances
      ? (id) => {
          const next = choices.find((choice) => choice.id === id)
          if (!next) return
          setCurrentId(id)
          setModelId(modelsOf(next.provider)[0]?.id ?? '')
          setEffortId(effortOf(next.provider))
          setFast(next.provider.mark !== 'codex')
        }
      : undefined
  }

  return {
    harness,
    provider: current.provider,
    codex: current.provider.mark === 'codex',
    models,
    modelId,
    effort: defaultEffortId ? { valueId: effortId, defaultId: defaultEffortId } : undefined,
    fast: { enabled: fast },
    onModelChange: (id: string) => {
      setModelId(id)
      const levels = models.find((candidate) => candidate.id === id)?.effortLevels ?? []
      if (!levels.some((level) => level.id === effortId)) setEffortId(levels.at(-1)?.id ?? '')
    },
    onEffortChange: setEffortId,
    onFastChange: setFast
  }
}
