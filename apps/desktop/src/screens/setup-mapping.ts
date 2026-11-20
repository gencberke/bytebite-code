import type { SetupState } from '@/generated/contracts'
import type { ProviderSetupView } from '@/components/new-session/provider-setup-view'
import { providerVersionLabel } from './provider-mapping.ts'
export function providerSetup(setup: SetupState, noticeMessage?: string): ProviderSetupView {
  const selection = setup.selection
  return {
    provider: setup.provider,
    workspace: setup.workspace,
    mode: setup.runtimeMode,
    checking: setup.checking,
    version: providerVersionLabel(setup.provider, setup.availability?.version),
    executable: setup.availability?.executable,
    error: setup.error === noticeMessage ? undefined : (setup.error ?? undefined),
    models: setup.availability?.models ?? [],
    model: selection?.model,
    efforts: setup.availability?.models.find((m) => m.id === selection?.model)?.efforts ?? [],
    effort: selection?.effort ?? undefined
  }
}
