// How the title model setting words its choices and why new Sessions fall back to their first
// message.

export function titleChoiceLabel(provider: string, instance: string, model: string) {
  return `${provider} · ${instance} · ${model}`
}

/** The saved choice the catalog no longer offers. */
export function unavailableTitleChoiceLabel(instance: string, model: string) {
  return `${instance} · ${model} (unavailable)`
}

const fallback = 'New Sessions use their first message as a title.'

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
