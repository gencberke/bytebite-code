// Match the gallery's import.meta.glob without executing a component or starting Vite.
import { existsSync, globSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { posix } from 'node:path'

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
export function fixtureImpact(changed) {
  if (
    !changed.some(
      (file) =>
        file.startsWith('apps/desktop/src-tauri/icons/') ||
        file.startsWith(root) ||
        file === 'apps/desktop/package.json' ||
        file === 'apps/desktop/fixtures.html'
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
  const shared =
    affected.has(root + 'fixtures/main.tsx') ||
    changed.some((file) => file.endsWith('.css') || file === 'apps/desktop/fixtures.html')
  return { ids: previews.filter((file) => shared || affected.has(file)).map(id), removed }
}
