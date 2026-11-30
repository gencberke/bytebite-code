// The native runner's command line. Every argument must be one of these, so a
// typo or a merged shell word fails before anything is built or opened instead
// of silently selecting the full suite.
export const NATIVE_SWITCHES = [
  '--built',
  '--release',
  '--live',
  '--codex',
  '--claude',
  '--antigravity',
  '--history',
  '--foundation',
  '--continuation',
  '--projects',
  '--ui-focus',
  '--ui-parity',
  '--paged-history',
  '--work-modes',
  '--holistic',
  '--installed-titles',
  '--installed-questions'
]
// `--runner` and `--binary` are passed only by the runner to its own child process.
export const NATIVE_OPTIONS = ['--case', '--stage', '--runner', '--binary']

export const NATIVE_USAGE = `Usage: pnpm test:native [${NATIVE_SWITCHES.join('] [')}] [--case <id>] [--stage <root>]`

/** Returns the switches and option values, or throws naming the first argument it refuses. */
export function parseNativeArguments(argumentsList) {
  const switches = new Set()
  const options = {}
  for (let index = 0; index < argumentsList.length; index += 1) {
    const argument = argumentsList[index]
    if (NATIVE_SWITCHES.includes(argument)) {
      switches.add(argument)
    } else if (NATIVE_OPTIONS.includes(argument)) {
      const value = argumentsList[index + 1]
      if (value === undefined || value === '' || value.startsWith('-'))
        throw new Error(`${argument} needs a value${value === undefined ? '' : `, not '${value}'`}`)
      if (argument in options) throw new Error(`${argument} was given more than once`)
      options[argument] = value
      index += 1
    } else {
      throw new Error(`Unknown argument '${argument}'`)
    }
  }
  if ('--stage' in options) {
    if (!switches.has('--built') || !switches.has('--release')) throw new Error('--stage needs --built and --release')
    if ('--runner' in options || '--binary' in options) throw new Error('--stage is only for the launching runner')
  }
  return { switches, options }
}
