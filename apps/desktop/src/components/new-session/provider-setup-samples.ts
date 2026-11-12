import type { ProviderSetupView } from './provider-setup-view'

export const unconfiguredSetup: ProviderSetupView = {
  provider: 'Codex',
  workspace: '/work/sphyrna-fixture',
  checking: false,
  mode: 'workspace-write · on-request · user approvals',
  models: [],
  efforts: []
}

export const readySetup: ProviderSetupView = {
  ...unconfiguredSetup,
  version: 'codex-cli 0.167.0',
  executable: '/usr/local/bin/codex',
  models: [{ id: 'fixture-model', label: 'Fixture Codex model' }],
  model: 'fixture-model',
  efforts: ['low', 'medium', 'high'],
  effort: 'low'
}
