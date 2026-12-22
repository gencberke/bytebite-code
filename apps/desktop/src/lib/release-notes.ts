export type ReleaseNotes = { version: string; notes: string }

// Desktop tags are X.Y.Z or X.Y.Z-beta.N. Stable follows every beta of the same base.
export function compareVersions(a: string, b: string) {
  const [left = '', leftBeta] = a.split('-beta.')
  const [right = '', rightBeta] = b.split('-beta.')
  return (
    left.localeCompare(right, 'en', { numeric: true }) ||
    (leftBeta === undefined
      ? Number(rightBeta !== undefined)
      : rightBeta === undefined
        ? -1
        : Number(leftBeta) - Number(rightBeta))
  )
}

export function installedHistory(files: Record<string, string>, version: string) {
  return Object.entries(files)
    .map(([path, notes]) => ({ version: path.slice(path.lastIndexOf('/') + 1, -3), notes }))
    .filter(
      (entry) => compareVersions(entry.version, version) <= 0 && (!entry.version.includes('-') || version.includes('-'))
    )
    .sort((a, b) => compareVersions(b.version, a.version))
}

export function recordUpgrade(storage: Storage, version: string, legacyInstall = false) {
  const key = 'bytebite.lastAppVersion'
  const previous = storage.getItem(key)
  if (previous && compareVersions(previous, version) >= 0) return false
  storage.setItem(key, version)
  return Boolean(previous) || legacyInstall
}
