// Provider update labels shared by the status bar and Settings.

export function providerInstanceName(provider: string, instance: string) {
  return `${provider} · ${instance}`
}

export function outdatedUpdateLabel(provider: string, versionUnverified: boolean) {
  return versionUnverified ? `${provider} version unverified` : `${provider} still needs an update`
}
