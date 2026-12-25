// Match the gallery's import.meta.glob without executing a component or starting Vite.
import { existsSync, globSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { posix } from 'node:path'
import { committedFile } from './source-identity.mjs'

const desktop = createRequire(new URL('../apps/desktop/package.json', import.meta.url))
const root = 'apps/desktop/src/'
const suffix = '.fixture.tsx'
const id = (path) => path.slice(root.length, -suffix.length)
const files = () => globSync(root + '**/*').map((file) => file.replaceAll('\\', '/'))
const fixtures = (paths) => paths.filter((path) => path.endsWith(suffix)).sort()

export const galleryIds = () => fixtures(files()).map(id)

function imports(path, source) {
  const { parseSync } = desktop('vite')
  const { module, errors } = parseSync(path, source)
  if (errors.length) throw new Error(`Cannot inspect ${path}: ${errors[0].message}`)
  const requests = []
  for (const { moduleRequest, entries } of module.staticImports)
    if (!entries.length || entries.some((entry) => !entry.isType)) requests.push(moduleRequest.value)
  for (const { entries } of module.staticExports)
    for (const entry of entries) if (entry.moduleRequest && !entry.isType) requests.push(entry.moduleRequest.value)
  for (const { moduleRequest } of module.dynamicImports) {
    const arg = source.slice(moduleRequest.start, moduleRequest.end)
    const literal = /^(['"`])([^'"`$]+)\1$/.exec(arg)
    if (literal) requests.push(literal[2])
  }
  return requests
}

// Work back from changed modules to every importing preview. A shared demo,
// barrel export or import cycle must not hide a second consumer.
export function fixtureImpact(changed, base = 'HEAD') {
  const shared = changed.some((path) => sharedInput(path, base))
  if (
    !shared &&
    !changed.some(
      (file) =>
        file.startsWith('apps/desktop/src-tauri/icons/') ||
        file.startsWith(root) ||
        file === 'apps/desktop/package.json'
    )
  )
    return null
  const all = files()
  const current = new Set(all)
  const previews = fixtures(all)
  const removed = fixtures(changed)
    .filter((file) => !current.has(file))
    .map(id)
  const consumers = new Map()
  const pending = new Set([...previews, root + 'fixtures/main.tsx'])
  for (const file of pending) {
    if (!current.has(file) || !/\.tsx?$/.test(file)) continue
    for (const request of imports(file, readFileSync(file, 'utf8'))) {
      if (!request.startsWith('.') && !request.startsWith('@/')) continue
      const base = request.startsWith('@/') ? root + request.slice(2) : posix.join(posix.dirname(file), request)
      const path = base.split('?')[0].replace(/\.js$/, '')
      if (!path.startsWith(root) && path.startsWith('apps/desktop/') && existsSync(path)) current.add(path)
      const candidates = [path + '.ts', path + '.tsx', path, path + '/index.ts', path + '/index.tsx']
      const dependency = candidates.find((candidate) => current.has(candidate) && /\.[^/]+$/.test(candidate))
      if (!dependency) throw new Error(`Unresolved preview dependency ${request} in ${file}`)
      pending.add(dependency)
      if (!consumers.has(dependency)) consumers.set(dependency, [])
      consumers.get(dependency).push(file)
    }
  }
  const affected = new Set(changed)
  for (const path of affected) for (const consumer of consumers.get(path) ?? []) affected.add(consumer)
  const entireGallery = shared || affected.has(root + 'fixtures/main.tsx')
  return { ids: previews.filter((file) => entireGallery || affected.has(file)).map(id), removed }
}

// A version-only bump reaches consumers of the manifest directly. A dependency
// or build configuration change can affect components with no local import path.
function sharedInput(path, base) {
  if (path === 'apps/desktop/package.json' || path === 'package.json') {
    try {
      const before = JSON.parse(committedFile(base, path))
      const after = JSON.parse(readFileSync(path, 'utf8'))
      if (path === 'apps/desktop/package.json') {
        delete before.version
        delete after.version
      }
      delete before.scripts
      delete after.scripts
      return JSON.stringify(before) !== JSON.stringify(after)
    } catch {
      return true
    }
  }
  return (
    ['pnpm-lock.yaml', 'pnpm-workspace.yaml', 'apps/desktop/fixtures.html', 'apps/desktop/vite.config.ts'].includes(
      path
    ) ||
    (path.startsWith(root) && path.endsWith('.css'))
  )
}
