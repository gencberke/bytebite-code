export type ProviderSetupView = {
  provider: string
  workspace: string
  checking: boolean
  version?: string
  executable?: string
  mode: string
  error?: string
  models: { id: string; label: string }[]
  model?: string
  efforts: string[]
  effort?: string
}
