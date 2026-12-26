import { useState } from 'react'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import type { DashboardView, DashboardActions } from './dashboard-view'

export function DashboardModelPicker({
  view,
  actions,
  field
}: {
  view: Pick<DashboardView, 'catalogs' | 'model' | 'effort' | 'busy'>
  actions: Pick<DashboardActions, 'update' | 'setEffort'>
  /** The settings row that holds it; the composer's chip without one. */
  field?: { label: string; descriptionId: string }
}) {
  // Browsing the rail must not change the account used by scheduled recaps.
  const [preview, setPreview] = useState<string>()
  const selected = view.catalogs.find((c) => c.models.some((m) => m.choiceId === view.model))
  const catalog = view.catalogs.find((c) => c.id === preview) ?? selected ?? view.catalogs[0]
  if (!catalog) return <span className="px-2 text-xs">No supported model</span>
  const model = catalog.models.find((m) => m.choiceId === view.model)
  return (
    <ModelOptionsPicker
      align={field ? 'end' : 'start'}
      field={field}
      provider={catalog.provider}
      harness={{ instances: view.catalogs, instanceId: catalog.id, onChange: setPreview }}
      models={catalog.models}
      modelId={model?.id ?? ''}
      effort={model && view.effort ? { valueId: view.effort, defaultId: model.defaultEffort } : undefined}
      options={[]}
      disabledReason={view.busy}
      onClose={() => setPreview(undefined)}
      onClear={view.model ? () => actions.update({ model: '' }) : undefined}
      onModelChange={(id) => {
        const choice = catalog.models.find((m) => m.id === id)
        if (choice) actions.update({ model: choice.choiceId })
      }}
      onEffortChange={actions.setEffort}
      onFastChange={() => {}}
      onOptionChange={() => {}}
    />
  )
}
