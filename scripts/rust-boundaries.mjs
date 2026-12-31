import { runTool } from './toolchain.mjs'
import { dirname, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

// Check declarations rather than the resolved graph: Cargo's resolved graph can
// omit optional dependencies and dependencies for targets other than this host.
// Check normal and build dependencies; only dev dependencies are exempt.
export function checkRustBoundaries(metadata) {
  if (!metadata || !Array.isArray(metadata.packages) || !Array.isArray(metadata.workspace_members)) {
    throw new Error('Cargo metadata must contain packages and workspace_members arrays')
  }
  const byId = new Map()
  for (const pkg of metadata.packages) {
    if (
      !pkg ||
      typeof pkg.id !== 'string' ||
      typeof pkg.name !== 'string' ||
      typeof pkg.manifest_path !== 'string' ||
      !Array.isArray(pkg.dependencies) ||
      byId.has(pkg.id)
    ) {
      throw new Error('Cargo metadata contains an invalid or duplicate package')
    }
    byId.set(pkg.id, pkg)
  }
  const members = metadata.workspace_members.map((id) => {
    const pkg = byId.get(id)
    if (!pkg) throw new Error(`Workspace member missing from Cargo metadata: ${id}`)
    return pkg
  })
  const byName = new Map()
  const byPath = new Map()
  for (const pkg of members) {
    const path = resolve(dirname(pkg.manifest_path))
    if (byName.has(pkg.name) || byPath.has(path)) throw new Error(`Duplicate workspace package: ${pkg.name}`)
    byName.set(pkg.name, pkg)
    byPath.set(path, pkg)
  }
  const presentation = 'bytebite-code-native'
  const client = 'bytebite-code-native-client'
  for (const name of ['bytebite-code-engine', 'bytebite-code-codex', 'bytebite-code-claude', presentation, client]) {
    if (!byName.has(name)) throw new Error(`Required workspace package missing: ${name}`)
  }
  const graph = new Map()
  for (const pkg of members) {
    const edges = []
    for (const dep of pkg.dependencies) {
      if (
        !dep ||
        typeof dep.name !== 'string' ||
        ![null, 'dev', 'build'].includes(dep.kind) ||
        !(dep.path == null || typeof dep.path === 'string')
      ) {
        throw new Error(`Invalid dependency metadata in ${pkg.name}`)
      }
      if (dep.kind === 'dev') continue
      let target = null
      if (dep.path != null) {
        target = byPath.get(resolve(dep.path))
        if (!target || target.name !== dep.name) {
          throw new Error(`Unknown path dependency ${dep.name} in ${pkg.name}: ${dep.path}`)
        }
      }
      edges.push({ name: dep.name, target })
    }
    graph.set(pkg.name, edges)
  }
  const adapterNames = [
    'bytebite-code-codex',
    'bytebite-code-claude',
    'bytebite-code-antigravity',
    'bytebite-code-opencode',
    'bytebite-code-acp'
  ]
  const adapters = new Set(adapterNames.filter((name) => byName.has(name)))
  const engineRoots = ['bytebite-code-engine', 'bytebite-code-queue'].filter((name) => byName.has(name))
  const violations = []
  function traverse(root, forbidden, stopAt) {
    const seen = new Set([root])
    const pending = [[root, [root]]]
    while (pending.length) {
      const [name, path] = pending.shift()
      for (const edge of graph.get(name)) {
        const next = [...path, edge.name]
        if (forbidden(edge.name)) violations.push(next.join(' -> '))
        if (edge.target && edge.name !== stopAt && !seen.has(edge.name)) {
          seen.add(edge.name)
          pending.push([edge.name, next])
        }
      }
    }
  }
  const desktop = (name) => name === 'bytebite-code-desktop' || /^tauri(?:[-_]|$)/.test(name)
  const ui = (name) => name === presentation || desktop(name) || /^gpui(?:[-_]|$)/.test(name)
  const platform = 'bytebite-code-desktop-platform'
  const hostLayer = (name) => name === client || name === platform || adapters.has(name) || ui(name)
  if (byName.has(platform)) traverse(platform, (name) => engineRoots.includes(name) || hostLayer(name))
  for (const root of engineRoots) traverse(root, hostLayer)
  for (const root of adapters) traverse(root, (name) => engineRoots.includes(name))
  // Only the actual workspace client can hide its implementation from presentation.
  // Stop at that edge so a second route to the same crate is still checked.
  // Cargo's dep.name is the package name even when the import is renamed.
  const endpoint = 'bytebite-code-agent-endpoint'
  const internals = new Set([
    ...engineRoots,
    ...adapterNames,
    endpoint,
    'bytebite-code-remote',
    'bytebite-code-checkpoint',
    'bytebite-code-runtime',
    'bytebite-code-owned-process',
    'rusqlite',
    'libsqlite3-sys'
  ])
  traverse(presentation, (name) => internals.has(name) || desktop(name), client)
  traverse(client, ui)
  // Only the host wires the endpoint to the engine.
  if (byName.has(endpoint)) traverse(endpoint, (name) => engineRoots.includes(name) || hostLayer(name))
  for (const root of engineRoots) traverse(root, (name) => name === endpoint)
  // The shared endpoint suite holds the engine for the adapters' tests. Nothing ships it.
  const conformance = 'bytebite-code-agent-endpoint-conformance'
  for (const [name, edges] of graph) {
    if (edges.some((edge) => edge.name === conformance)) violations.push(`${name} -> ${conformance}`)
  }
  // The process constructor (platform seam 6) lies beneath every crate that
  // starts a process and reaches none of ours. Git reads and providers stay
  // apart: the checkpoint and runtime crates never depend on each other.
  const constructor = 'bytebite-code-owned-process'
  if (byName.has(constructor)) traverse(constructor, (name) => byName.has(name))
  const apart = ['bytebite-code-checkpoint', 'bytebite-code-runtime'].filter((name) => byName.has(name))
  if (apart.length === 2) {
    traverse(apart[0], (name) => name === apart[1])
    traverse(apart[1], (name) => name === apart[0])
  }
  return violations
}

function main() {
  const result = runTool('cargo', ['metadata', '--format-version', '1', '--no-deps'], {
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024
  })
  if (result.error || result.status !== 0) throw new Error(`cargo metadata failed: ${result.error ?? result.stderr}`)
  const violations = checkRustBoundaries(JSON.parse(result.stdout))
  if (violations.length)
    throw new Error(`Forbidden Rust non-dev dependencies:\n${violations.map((path) => `  ${path}`).join('\n')}`)
  console.log('Rust non-dev dependency boundaries passed.')
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    main()
  } catch (error) {
    console.error(`Rust dependency boundary check failed: ${error.message}`)
    process.exitCode = 1
  }
}
