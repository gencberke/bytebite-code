// Which steps of `pnpm check` a set of changed paths can affect, apart from
// the runner so the rules can be tested. The rules only ever leave out a step
// no changed path can reach: an unknown path, or a clean tree, runs everything.

const DOCS = [/^docs\//, /^[^/]+\.md$/]
// The generated contracts are UI source: `contracts` fails when they are stale,
// so a Rust change that alters the wire always shows up as a UI path too.
const UI = [/^apps\/desktop\/src\//, /^apps\/desktop\/tests\//, /^tests\/app\//, /^tests\/session-detail-cost\.mjs$/]
const RUST = [/^crates\//, /^apps\/desktop\/src-tauri\//]

const kind = (path) => {
  if (['.codex/config.toml', '.claude/settings.json'].includes(path)) return 'settings'
  if (DOCS.some((rule) => rule.test(path))) return 'docs'
  if (UI.some((rule) => rule.test(path))) return 'ui'
  if (RUST.some((rule) => rule.test(path))) return 'rust'
  return 'other'
}

// The slow steps, each with the kinds of path that cannot change its result.
const UNAFFECTED_BY = {
  'engine-integration': ['docs', 'settings', 'ui'],
  'ui-component-tests': ['docs', 'settings', 'rust']
}

/**
 * Splits step names into those to run and those the changed paths cannot affect.
 * `changedPaths` are the uncommitted paths, relative to the repository root.
 */
export function selectSteps(names, changedPaths) {
  const all = { run: [...names], skipped: [] }
  if (changedPaths.length === 0) return all
  const kinds = new Set(changedPaths.map(kind))
  if (kinds.has('other')) return all
  const skip = (name) => {
    if (kinds.size === 1 && kinds.has('docs')) return name === 'documentation' ? null : 'only documentation changed'
    if (kinds.has('settings') && !kinds.has('rust') && !kinds.has('ui'))
      return ['documentation', 'tooling-tests'].includes(name) ? null : 'only agent settings and documentation changed'
    const unaffected = UNAFFECTED_BY[name]
    return unaffected && [...kinds].every((changed) => unaffected.includes(changed))
      ? `no ${name === 'engine-integration' ? 'Rust' : 'UI'} path changed`
      : null
  }
  const skipped = names.map((name) => ({ name, reason: skip(name) })).filter((step) => step.reason)
  return { run: names.filter((name) => !skipped.some((step) => step.name === name)), skipped }
}
