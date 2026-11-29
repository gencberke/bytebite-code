import type { SettingsState, TitleModelSelection } from '@/app-source/settings-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { SidebarPreferences } from '@/app-source/sidebar-preferences-source'
import type { ApplicationSettingsView } from '@/components/settings/application-settings-view'
import {
  titleChoiceLabel,
  titleFallbackNotice,
  unavailableTitleChoiceLabel
} from '../components/settings/application-settings-wording.ts'

export function titleChoiceId(value: Pick<TitleModelSelection, 'providerInstance' | 'model'>) {
  return JSON.stringify([value.providerInstance, value.model])
}

function titleModelView(
  value: TitleModelSelection | null,
  providers?: ProviderState
): NonNullable<ApplicationSettingsView['title']> {
  const instance = providers?.instances.find((entry) => entry.id === value?.providerInstance)
  const model = instance?.models.find((entry) => entry.id === value?.model)
  const choices = (providers?.instances ?? []).flatMap((entry) =>
    entry.models.map((model) => ({
      id: titleChoiceId({ providerInstance: entry.id, model: model.id }),
      label: titleChoiceLabel(entry.provider, entry.name, model.label)
    }))
  )
  if (!value)
    return {
      selected: '',
      choices,
      effort: null,
      efforts: [],
      notice: titleFallbackNotice({ kind: 'unset' })
    }
  const selected = titleChoiceId(value)
  if (!choices.some((choice) => choice.id === selected))
    choices.unshift({
      id: selected,
      label: unavailableTitleChoiceLabel(instance?.name ?? value.providerInstance, value.model)
    })
  const unavailable =
    !model ||
    !instance ||
    instance.catalogStale ||
    (instance.status !== 'ready' && instance.status !== 'unsupported') ||
    (value.effort !== null && !model.efforts.includes(value.effort))
  return {
    selected,
    choices,
    effort: value.effort ?? model?.defaultEffort ?? null,
    efforts: model?.efforts ?? [],
    notice: instance?.titleUnavailableReason
      ? titleFallbackNotice({ kind: 'provider', reason: instance.titleUnavailableReason })
      : unavailable
        ? titleFallbackNotice({ kind: 'unavailable' })
        : undefined
  }
}

export function applicationSettingsView(
  settings: SettingsState,
  providers?: ProviderState,
  sidebar?: SidebarPreferences
): ApplicationSettingsView {
  const { draft, load } = settings
  return {
    sidebar: sidebar && { sidebarView: sidebar.view, activityOrder: sidebar.activityOrder },
    keepRunning: draft.keepRunning,
    autoContinue: draft.autoContinue,
    followUpBehavior: draft.followUpBehavior,
    editor: draft.editor,
    fileLinkTarget: draft.fileLinkTarget,
    defaultPermission: draft.defaultPermission === undefined ? undefined : (draft.defaultPermission ?? 'provider'),
    title: draft.titleModel === undefined ? undefined : titleModelView(draft.titleModel, providers),
    save:
      load?.status === 'loading'
        ? { status: 'loading' }
        : load?.status === 'error'
          ? { status: 'read-error', error: load.error }
          : { status: settings.status, error: settings.error ?? undefined }
  }
}
