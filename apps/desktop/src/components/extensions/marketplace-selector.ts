import type { Marketplace } from './extension-view'

const SEMVER =
  /^(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)(?:-(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/

function part(value: string) {
  return value.length <= 110 && /^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(value)
}

function packageName(value: string) {
  if (!value.startsWith('@')) return part(value)
  const name = value.slice(1)
  const slash = name.indexOf('/')
  return slash > 0 && slash === name.lastIndexOf('/') && part(name.slice(0, slash)) && part(name.slice(slash + 1))
}

/** The engine permits a typed selector without a listing only for these exact forms. */
export function validDirectSelector(market: Pick<Marketplace, 'packages'>, selector: string) {
  const at = selector.lastIndexOf('@')
  if (at <= 0) return false
  const name = selector.slice(0, at)
  const suffix = selector.slice(at + 1)
  if (market.packages) return packageName(name) && suffix.length <= 96 && SEMVER.test(suffix)
  return part(name) && (suffix === 'antigravity-plugins-official' || suffix === 'antigravity-plugins-partners')
}
