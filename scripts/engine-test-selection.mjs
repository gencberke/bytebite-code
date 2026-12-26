export const engineTestPackages = [
  'bytebite-code-engine',
  'bytebite-code-agent-endpoint',
  'bytebite-code-checkpoint',
  'bytebite-code-contracts',
  'bytebite-code-queue',
  'bytebite-code-codex',
  'bytebite-code-claude',
  'bytebite-code-acp',
  'bytebite-code-antigravity',
  'bytebite-code-opencode',
  'bytebite-code-runtime',
  'bytebite-code-provider',
  'bytebite-code-provider-test-support'
]

export const engineTestUsage = `Usage: pnpm test:engine [--suite <target or package::target>] [--test <exact test name>] | --shard <index/count>
Without selectors, run all existing engine/provider checks and doc tests.
Release shards are numbered from 1. Shard 1 also runs measurement targets and doc tests.
A package name selects its library tests. Ambiguous or empty selections fail.`

export function parseEngineSelection(args) {
  const selection = {}
  if (args[0] === '--') args = args.slice(1)
  if (args.length === 1 && args[0] === '--help') return { help: true }
  if (args[0] === '--shard') {
    const [index, count] = (args[1] ?? '').split('/').map(Number)
    if (args.length !== 2 || !/^[1-9]\d*\/[1-9]\d*$/.test(args[1]) || !Number.isSafeInteger(count) || index > count)
      throw new Error(`Invalid engine shard.\n${engineTestUsage}`)
    return { shard: { index, count } }
  }
  for (let index = 0; index < args.length; index += 2) {
    const key = { '--suite': 'suite', '--test': 'test' }[args[index]]
    const value = args[index + 1]
    if (!key || !value?.trim() || value.startsWith('--') || selection[key]) {
      throw new Error(`Invalid engine test arguments.\n${engineTestUsage}`)
    }
    selection[key] = value
  }
  return selection
}

// Cargo can emit binaries in a different order on each runner. Interleave
// sorted cases so even a single slow suite is shared across runners.
export function shardEngineTests(suites, { index, count }) {
  const selected = []
  let offset = 0
  for (const suite of suites.toSorted((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))) {
    const tests = suite.tests.toSorted().filter((_, i) => (offset + i) % count === index - 1)
    offset += suite.tests.length
    if (tests.length) selected.push({ ...suite, tests })
  }
  if (!selected.length) throw new Error('Empty engine shard')
  return selected
}

export function resolveEngineSuite(packages, selector) {
  if (!selector) return undefined
  const candidates = packages
    .filter((pkg) => engineTestPackages.includes(pkg.name))
    .flatMap((pkg) =>
      pkg.targets
        .filter((target) => target.test && target.kind.some((kind) => ['lib', 'bin', 'test'].includes(kind)))
        .map((target) => ({ package: pkg.name, target, id: `${pkg.name}::${target.name}` }))
    )
  const matches = candidates.filter(
    (suite) =>
      suite.id === selector ||
      suite.target.name === selector ||
      (suite.package === selector && suite.target.kind.includes('lib'))
  )
  if (matches.length !== 1) {
    const choices = matches.length ? matches : candidates
    throw new Error(
      `${matches.length ? 'Ambiguous' : 'Unknown'} engine suite: ${selector}. Choose one:\n${choices.map((suite) => `  ${suite.id}`).join('\n')}`
    )
  }
  return matches[0]
}

export function listedEngineTests(output) {
  return output
    .split(/\r?\n/)
    .filter((line) => line.endsWith(': test'))
    .map((line) => line.slice(0, -6))
}

export function selectEngineTest(suites, selector) {
  const all = suites.flatMap((suite) => suite.tests.map((name) => ({ ...suite, test: name })))
  const exact = all.filter((suite) => suite.test === selector)
  const matches = exact.length ? exact : all.filter((suite) => suite.test.endsWith(`::${selector}`))
  if (matches.length !== 1) {
    throw new Error(
      `${matches.length ? 'Ambiguous' : 'Unknown'} engine test: ${selector}.` +
        (matches.length
          ? ` Select a suite and full test name:\n${matches.map((suite) => `  ${suite.id} --test ${suite.test}`).join('\n')}`
          : ' Use --suite to narrow the search or check the exact test name.')
    )
  }
  return matches[0]
}
