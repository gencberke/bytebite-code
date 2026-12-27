import type { InstalledExtension, NativeTarget, ServerInput } from './extension-view'
import { serverDirectory, type ServerListing } from './server-directory'

/** One server, wherever it is declared. Its address groups the declarations and stays in the engine. */
export type ServerProduct = {
  id: string
  name: string
  kind: 'MCP server'
  artwork?: string | null
  listing?: ServerListing
  defaults: InstalledExtension[]
  projects: InstalledExtension[]
}

export function serverProducts(items: InstalledExtension[]): ServerProduct[] {
  const products = new Map<string, ServerProduct>()
  for (const item of items) {
    if (item.kind !== 'MCP server') continue
    const key = 'server:' + (item.endpoint ?? item.id)
    const listing = serverDirectory.find((entry) => entry.name === item.service)
    const product = products.get(key) ?? {
      id: key,
      name: listing?.name ?? item.name,
      kind: 'MCP server',
      artwork: item.artwork,
      listing,
      defaults: [],
      projects: []
    }
    ;(item.target.project ? product.projects : product.defaults).push(item)
    products.set(key, product)
  }
  return [...products.values()]
}

export function inUse(item: InstalledExtension) {
  return item.enabled !== false && item.target.harnesses.some((p) => !item.excluded?.includes(p.id))
}

/** What another harness needs to add this server, or nothing when only its own harness can copy it. */
export function serverInput(product: ServerProduct): ServerInput | undefined {
  if (product.listing) return { name: product.listing.id, url: product.listing.source }
  const item = [...product.defaults, ...product.projects].find((entry) => entry.origin)
  if (!item?.origin) return undefined
  return { name: product.name.replace(/[^a-zA-Z0-9_-]/g, '-').slice(0, 40), from: item.origin }
}

/** The engine gives each added server a unique ID that starts with its chosen name. */
export function addedServer(items: InstalledExtension[], target: NativeTarget, name: string) {
  return items.find((item) => item.target.id === target.id && item.nativeName.startsWith(name + '--bb-'))
}

export function harnessNames(target: NativeTarget) {
  return joined(target.harnesses.map((p) => p.name))
}

export function joined(names: string[]) {
  return names.length < 2 ? (names[0] ?? '') : names.slice(0, -1).join(', ') + ' and ' + names.at(-1)
}

export function validName(name: string) {
  return /^[a-zA-Z0-9_-]{1,40}$/.test(name) && !/^(?:bytebite-code|codex_apps)$/i.test(name) && !name.includes('--bb-')
}

export function validUrl(value: string) {
  if (
    new TextEncoder().encode(value).length > 2048 ||
    !value.startsWith('https://') ||
    /[\s\\{}$?#\p{Cc}]/u.test(value)
  )
    return false
  try {
    const url = new URL(value)
    return !!url.host && !url.username && !url.password
  } catch {
    return false
  }
}
