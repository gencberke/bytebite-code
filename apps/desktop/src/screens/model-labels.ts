import type { ProviderState } from '@/app-source/provider-source'
import type { DraftState } from '@/generated/contracts'
import { modelLabeller } from './session-list-mapping'

export type ModelLabel = (model: string, providerInstance?: string) => string

/** Model display names from the provider catalog; a model without an instance belongs to `defaultInstance`. */
export function modelLabels(providers: ProviderState | undefined, setup: DraftState | null | undefined) {
  return (defaultInstance?: string): ModelLabel =>
    providers
      ? (model: string, providerInstance = defaultInstance) =>
          providers.instances.find((entry) => entry.id === providerInstance)?.models.find((entry) => entry.id === model)
            ?.label ?? model
      : modelLabeller(setup)
}
