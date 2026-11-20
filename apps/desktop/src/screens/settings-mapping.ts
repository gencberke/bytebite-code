import type { SettingsState, TitleModelSelection } from '@/app-source/settings-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { ApplicationSettingsView } from '@/components/settings/application-settings-view'

export function titleChoiceId(value: Pick<TitleModelSelection, 'providerInstance' | 'model'>) {
  return JSON.stringify([value.providerInstance, value.model])
}

export function applicationSettingsView(settings: SettingsState, providers?: ProviderState): ApplicationSettingsView {
  const value = settings.draft
  const instance = providers?.instances.find((entry) => entry.id === value.titleModel.providerInstance)
  const model = instance?.models.find((entry) => entry.id === value.titleModel.model)
  const selected = titleChoiceId(value.titleModel)
  const choices = (providers?.instances ?? []).flatMap((entry) =>
    entry.models.map((model) => ({
      id: titleChoiceId({ providerInstance: entry.id, model: model.id }),
      label: `${entry.provider} · ${entry.name} · ${model.label}`
    }))
  )
  if (!choices.some((choice) => choice.id === selected))
    choices.unshift({
      id: selected,
      label: `${instance?.name ?? value.titleModel.providerInstance} · ${value.titleModel.model} (unavailable)`
    })
  const unavailable =
    !model || !instance || instance.catalogStale || (instance.status !== 'ready' && instance.status !== 'unsupported')
  return {
    keepRunning: value.keepRunning,
    autoContinue: value.autoContinue,
    editor: value.editor,
    title: {
      selected,
      choices,
      effort: value.titleModel.effort,
      efforts: model?.efforts ?? [],
      notice: instance?.titleUnavailableReason
        ? `${instance.titleUnavailableReason} New Sessions use their first message as a title.`
        : unavailable
          ? 'The selected model is unavailable. New Sessions use their first message as a title.'
          : undefined
    },
    save: { status: settings.status, error: settings.error ?? undefined }
  }
}
