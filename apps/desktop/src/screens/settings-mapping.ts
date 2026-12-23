import { isWindowsPlatform } from '../lib/desktop-platform.ts'
import type { SettingsState, TitleModelSelection } from '@/app-source/settings-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { SidebarPreferences } from '@/app-source/sidebar-preferences-source'
import type { NotificationSettingsState } from '@/app-source/notifications-source'
import type { NotificationSettingsView } from '@/components/settings/notification-settings-view'
import type { ApplicationSettingsView, DefaultPermissionView } from '@/components/settings/application-settings-view'
import {
  permissionModesLine,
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
  const model = instance?.titleGeneration ? instance.models.find((entry) => entry.id === value?.model) : undefined
  const choices: NonNullable<ApplicationSettingsView['title']>['choices'] = (providers?.instances ?? [])
    .filter((entry) => entry.titleGeneration)
    .flatMap((entry) =>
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
      disabled: true,
      label: unavailableTitleChoiceLabel(instance?.name ?? value.providerInstance, value.model, instance?.provider)
    })
  const unavailable = !model || (value.effort !== null && !model.efforts.includes(value.effort))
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

const permissionChoices: DefaultPermissionView[] = ['provider', 'approval-required', 'auto-accept-edits', 'full-access']
const providerOrder = ['Codex', 'Claude', 'Antigravity', 'OpenCode'] as const

/**
 * For each default-permissions choice, the mode each provider will start in: the one its catalog
 * places at that level, or its own default (the engine's `default_runtime_mode`). One line per
 * provider kind; its named accounts share the catalog.
 */
export function permissionModesView(providers?: ProviderState): ApplicationSettingsView['permissionModes'] {
  const catalogs = new Map<string, NonNullable<ProviderState['instances'][number]['runtimeModes']>>()
  for (const instance of providers?.instances ?? [])
    if (instance.runtimeModes && !catalogs.has(instance.provider))
      catalogs.set(instance.provider, instance.runtimeModes)
  if (!catalogs.size) return undefined
  return Object.fromEntries(
    permissionChoices.map((choice) => [
      choice,
      permissionModesLine(
        providerOrder.flatMap((provider) => {
          const catalog = catalogs.get(provider)
          if (!catalog) return []
          const mode =
            (choice !== 'provider' && catalog.modes.find((entry) => entry.level === choice)) ||
            catalog.modes.find((entry) => entry.id === catalog.defaultId)
          return mode ? [{ provider, mode: mode.label }] : []
        })
      )
    ])
  )
}

export function applicationSettingsView(
  settings: SettingsState,
  providers?: ProviderState,
  sidebar?: SidebarPreferences
): ApplicationSettingsView {
  const { draft, load } = settings
  return {
    sidebar: sidebar && { sidebarView: sidebar.view },
    // Closing the last Windows window always exits after confirming active work.
    keepRunning: isWindowsPlatform ? undefined : draft.keepRunning,
    autoContinue: draft.autoContinue,
    autoResumeLimited: draft.autoResumeLimited,
    followUpBehavior: draft.followUpBehavior,
    // Before the cache expires is not built (GEN-73 slice 5): a saved one behaves, and shows, as When you return.
    idleCompaction:
      draft.idleCompaction === undefined ? undefined : draft.idleCompaction === 'off' ? 'off' : 'onReturn',
    editor: draft.editor,
    fileLinkTarget: draft.fileLinkTarget,
    defaultPermission: draft.defaultPermission === undefined ? undefined : (draft.defaultPermission ?? 'provider'),
    permissionModes: permissionModesView(providers),
    title: draft.titleModel === undefined ? undefined : titleModelView(draft.titleModel, providers),
    save:
      load?.status === 'loading'
        ? { status: 'loading' }
        : load?.status === 'error'
          ? { status: 'read-error', error: load.error }
          : { status: settings.status, error: settings.error ?? undefined }
  }
}

/** The Notifications page from the saved preferences and macOS's permission. */
export function notificationSettingsView(state: NotificationSettingsState): NotificationSettingsView {
  const { permission } = state
  return {
    value: state.preferences,
    block: permission === 'denied' || permission === 'unavailable' ? permission : undefined,
    asking: state.asking
  }
}
