// Provider update labels shared by the status bar and Settings.

export function providerInstanceName(provider: string, instance: string) {
  return `${provider} · ${instance}`
}

export function outdatedUpdateLabel(provider: string, versionUnverified: boolean) {
  return versionUnverified ? `${provider} version unverified` : `${provider} still needs an update`
}

/** One CLI can serve several signed-in accounts. Name the targets of the one-click action. */
export function updateImpact(providers: string[]) {
  const list = [...new Set(providers)]
  const names = list.length > 1 ? `${list.slice(0, -1).join(', ')} and ${list.at(-1)}` : list[0]
  return `Running turns finish on the current version. New messages to ${names} can be sent once ${list.length > 1 ? 'their updates finish' : 'its update finishes'}.`
}
