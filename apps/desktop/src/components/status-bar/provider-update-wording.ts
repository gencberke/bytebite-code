// How the status bar names an update's provider when two instances share it.

export function providerInstanceName(provider: string, instance: string) {
  return `${provider} · ${instance}`
}
