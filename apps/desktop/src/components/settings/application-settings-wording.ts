// How the title model setting words its choices and why new Sessions fall back to their first
// message.

export function titleChoiceLabel(provider: string, instance: string, model: string) {
  return `${provider} · ${instance} · ${model}`
}

/** The saved choice the catalog no longer offers; the reason leads, so a cut label still says it. */
export function unavailableTitleChoiceLabel(instance: string, model: string, provider?: string) {
  const label = provider ? titleChoiceLabel(provider, instance, model) : `${instance} · ${model}`
  return `Unavailable · ${label}`
}

/** The modes each provider uses for one default-permissions choice, in its own words. */
export function permissionModesLine(modes: { provider: string; mode: string }[]) {
  return modes.map(({ provider, mode }) => `${provider}: ${mode}`).join(' · ')
}

export function settingsSaveFailure(error?: string) {
  const reason = error?.trim() || 'Settings could not be saved.'
  return `${reason}${/[.!?]$/.test(reason) ? '' : '.'} Your last saved settings are still in use.`
}

/** Under Full access: what it lets an agent do. */
export const fullAccessCaution =
  'Agents edit files and run commands without asking first. Use it only for workspaces you trust.'

const fallback = 'New sessions use their first message as a title.'

/** No title model is chosen, the chosen one is unavailable, or its provider says why not. */
export type TitleFallback = { kind: 'unset' } | { kind: 'unavailable' } | { kind: 'provider'; reason: string }

export function titleFallbackNotice(fallbackReason: TitleFallback) {
  switch (fallbackReason.kind) {
    case 'unset':
      return fallback
    case 'unavailable':
      return `The selected model is unavailable. ${fallback}`
    case 'provider':
      return `${fallbackReason.reason} ${fallback}`
  }
}
