import { useMemo, useSyncExternalStore } from 'react'
import { dashboardFor } from '@/app/dashboard'
import type { DashboardView } from '@/components/dashboard/dashboard-view'
import type { SessionController } from '@/app/session-controller'
import type { DashboardSource } from '@/app-source/dashboard-source'
import type { ProviderState } from '@/app-source/provider-source'
import { effortLabel } from '@/components/composer/effort-wording'
import { providerMark } from './provider-mapping'
import { DashboardSettings } from '@/components/dashboard/dashboard-settings'

type Connection = { controller: SessionController; source: DashboardSource }
export function useDashboardModels(
  providers: ProviderState | undefined,
  state: Pick<DashboardView, 'model' | 'effort'>
) {
  const catalogs = useMemo(
    () =>
      providers?.instances
        .filter(
          (instance) =>
            instance.dashboardGeneration &&
            instance.status === 'ready' &&
            !instance.catalogStale &&
            !instance.titleUnavailableReason &&
            instance.models.length
        )
        .map((instance) => ({
          id: instance.id,
          name: instance.name,
          provider: { ...providerMark(instance.provider), branded: true },
          models: instance.models.map((m) => ({
            id: m.id,
            label: m.label,
            choiceId: JSON.stringify([instance.id, m.id]),
            defaultEffort: m.defaultEffort,
            effortLevels: m.efforts.map((id) => ({ id, label: effortLabel(id) }))
          }))
        })) ?? [],
    [providers]
  )
  const selection = useMemo(() => {
    for (const catalog of catalogs) {
      const model = catalog.models.find((m) => m.choiceId === state.model)
      if (model)
        return {
          providerInstance: catalog.id,
          model: model.id,
          effort: model.effortLevels.find((level) => level.id === state.effort)?.id ?? model.defaultEffort
        }
    }
  }, [catalogs, state.model, state.effort])
  return { catalogs, selection }
}

export function DashboardPreferences({ controller, source, providers }: Connection & { providers?: ProviderState }) {
  const flow = dashboardFor(controller, source)
  const state = useSyncExternalStore(flow.view.subscribe, flow.view.read)
  const { catalogs, selection } = useDashboardModels(providers, state)
  return (
    <DashboardSettings
      view={{
        catalogs,
        model: selection ? state.model : '',
        effort: selection?.effort,
        busy: state.busy,
        layout: state.layout,
        selectedProject: state.selectedProject,
        focusProject: state.focusProject
      }}
      actions={flow}
      minutes={state.interval}
      onChange={flow.configure}
      error={state.storageError}
    />
  )
}
