import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { executableName } from './toolchain.mjs'

// What `pnpm native:measure` accepts. Every argument must be known, so a typo or
// a merged shell word fails before any window opens.
export const MEASURE_OPTIONS = ['--workload', '--runs', '--summary']
export const MAX_RUNS = 20

export const measureUsage = (workloads) =>
  `Usage: pnpm native:measure [--workload <${['all', ...workloads].join('|')}>] [--runs <1-${MAX_RUNS}>]\n` +
  '       pnpm native:measure --summary <artifacts/measure/<run>>'

/** Returns `{ workloads, runs, summary }`, or throws naming the first argument it refuses. */
export function parseMeasureArguments(argumentsList, workloads) {
  const options = {}
  for (let index = 0; index < argumentsList.length; index += 1) {
    const argument = argumentsList[index]
    if (!MEASURE_OPTIONS.includes(argument)) throw new Error(`Unknown argument '${argument}'`)
    const value = argumentsList[index + 1]
    if (value === undefined || value === '' || value.startsWith('-'))
      throw new Error(`${argument} needs a value${value === undefined ? '' : `, not '${value}'`}`)
    if (argument in options) throw new Error(`${argument} was given more than once`)
    options[argument] = value
    index += 1
  }
  if (options['--summary'] && Object.keys(options).length > 1)
    throw new Error('--summary only summarizes an existing run; it takes no other argument')
  const workload = options['--workload'] ?? 'all'
  if (workload !== 'all' && !workloads.includes(workload)) throw new Error(`Unknown workload '${workload}'`)
  const runsText = options['--runs'] ?? '1'
  const runs = Number(runsText)
  if (!/^\d+$/.test(runsText) || runs < 1 || runs > MAX_RUNS)
    throw new Error(`--runs needs a whole number from 1 to ${MAX_RUNS}, not '${runsText}'`)
  return { workloads: workload === 'all' ? [...workloads] : [workload], runs, summary: options['--summary'] }
}

/**
 * Accept only a staged release build with the host's measure feature whose
 * executables still match the hashes its identity record lists.
 */
export async function readMeasureStage(root) {
  let identity
  try {
    identity = JSON.parse(await readFile(join(root, 'identity.json'), 'utf8'))
  } catch (error) {
    throw new Error(`The stage ${root} has no readable identity.json (${error.message})`, { cause: error })
  }
  if (identity.profile !== 'release')
    throw new Error(`The stage ${root} is a ${identity.profile} build; measurements need the release profile`)
  if (!identity.features?.['bytebite-code-desktop']?.includes('measure'))
    throw new Error(`The stage ${root} lacks the host's measure feature; build it with --measure`)
  const binaries = identity.stage?.binaries ?? []
  if (!binaries.length) throw new Error(`The identity record of ${root} lists no staged executables`)
  for (const binary of binaries) {
    let bytes
    try {
      bytes = await readFile(binary.staged)
    } catch (error) {
      throw new Error(`Staged executable ${binary.staged} is missing (${error.message})`, { cause: error })
    }
    if (createHash('sha256').update(bytes).digest('hex') !== binary.sha256)
      throw new Error(`Staged executable ${binary.staged} differs from its identity record`)
  }
  const host = binaries.find((binary) => basename(binary.staged) === executableName('bytebite-code-desktop'))
  if (!host) throw new Error(`The stage ${root} has no bytebite-code-desktop host`)
  return { identity, host: host.staged }
}
