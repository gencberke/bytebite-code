import type { SetupState } from '@/generated/contracts'
import type { ProviderSetupView } from '@/components/new-session/provider-setup-view'
export function providerSetup(setup: SetupState): ProviderSetupView {
  const selection = setup.selection
  return {
    provider: setup.provider,
    workspace: setup.workspace,
    mode: setup.runtimeMode,
    checking: setup.checking,
    version: setup.availability?.version,
    executable: setup.availability?.executable,
    error: setup.error ?? undefined,
    models: setup.availability?.models ?? [],
    model: selection?.model,
    efforts: setup.availability?.models.find((m) => m.id === selection?.model)?.efforts ?? [],
    effort: selection?.effort ?? undefined
  }
}
