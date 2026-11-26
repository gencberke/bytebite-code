import type { ProviderState } from '@/app-source/provider-source'
import type { DraftState } from '@/generated/contracts'
import { modelLabeller } from './session-list-mapping'

export type ModelLabel = (model: string, providerInstance?: string) => string

/**
 * Model display names from the provider catalog; a model without an instance belongs to
 * `defaultInstance`. A model keeps its name when its own instance has no catalog, as when that
 * account is signed out: another instance of the same provider names it ("opus" is "Opus 5.5"
 * for every Claude account). Only an id no catalog lists shows as itself.
 */
export function modelLabels(providers: ProviderState | undefined, setup: DraftState | null | undefined) {
  return (defaultInstance?: string): ModelLabel =>
    providers
      ? (model: string, providerInstance = defaultInstance) => {
          const own = providers.instances.find((entry) => entry.id === providerInstance)
          const named = (instance: (typeof providers.instances)[number]) =>
            instance.models.find((entry) => entry.id === model)?.label
          return (
            (own && named(own)) ??
            (own &&
              providers.instances
                .filter((entry) => entry !== own && entry.provider === own.provider)
                .map(named)
                .find((label) => label !== undefined)) ??
            model
          )
        }
      : modelLabeller(setup)
}
