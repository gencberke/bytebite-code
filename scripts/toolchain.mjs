// How a script starts cargo, pnpm and node, and the environment they get. Every
// script that runs a tool goes through here, so PATH, the temporary folder and
// executable names are decided once for each platform.
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { basename, delimiter, join, resolve } from 'node:path'

const windows = process.platform === 'win32'

// Windows names environment variables without regard to case: `Path` and `PATH`
// are one variable there, and a copy of `process.env` keeps whichever spelling it had.
const sameName = (key, name) => (windows ? key.toUpperCase() === name.toUpperCase() : key === name)
const variable = (environment, name) =>
  Object.entries(environment).find(([key, value]) => sameName(key, name) && value !== undefined)?.[1]

/** `base` with `entries` set, each replacing any spelling of that name `base` already has. */
export function environmentWith(base, entries) {
  const environment = { ...base }
  for (const [name, value] of Object.entries(entries)) {
    for (const key of Object.keys(environment)) if (sameName(key, name)) delete environment[key]
    environment[name] = value
  }
  return environment
}

/** Where rustup puts cargo; it comes first, as in an interactive shell. */
export const cargoBin = join(homedir(), '.cargo', 'bin')

/** The environment a tool gets: `base` with rustup's cargo ahead of its PATH, plus `entries`. */
export function toolEnvironment(entries = {}, base = process.env) {
  const path = variable(base, 'PATH')
  return environmentWith(base, { PATH: path ? `${cargoBin}${delimiter}${path}` : cargoBin, ...entries })
}

/**
 * Variables that send a child's temporary files, and Rust's `std::env::temp_dir()`,
 * to `directory`. Unix reads TMPDIR; Windows reads TMP, then TEMP.
 */
export const temporaryEnvironment = (directory) => ({
  TMPDIR: `${directory}/`,
  ...(windows ? { TMP: directory, TEMP: directory } : {})
})

/** The file name cargo gives the executable `name` on this platform. */
export const executableName = (name) => (windows ? `${name}.exe` : name)

/**
 * The pnpm this script can start without a shell. On Windows `pnpm` on PATH is a
 * batch shim, which Node cannot start directly and which `cmd.exe` would re-parse
 * the arguments of; the real entry is the pnpm that started this script, or the
 * executable or script a shim on PATH names.
 */
let pnpmEntry
function windowsPnpm() {
  if (pnpmEntry) return pnpmEntry
  const own = process.env.npm_execpath
  if (own && /^pnpm(\.|$)/i.test(basename(own)) && existsSync(own)) return (pnpmEntry = own)
  for (const directory of (variable(process.env, 'PATH') ?? '').split(delimiter).filter(Boolean)) {
    if (existsSync(join(directory, 'pnpm.exe'))) return (pnpmEntry = join(directory, 'pnpm.exe'))
    const shim = join(directory, 'pnpm.cmd')
    if (!existsSync(shim)) continue
    // npm, pnpm and corepack write their shims with cmd-shim: the target follows `%dp0%\` or `%~dp0\`.
    const target = [...readFileSync(shim, 'utf8').matchAll(/"%~?dp0%?\\([^"%]+)"/g)]
      .map((match) => resolve(directory, match[1]))
      .filter((path) => /\.(exe|[cm]?js)$/i.test(path) && !/^node\.exe$/i.test(basename(path)))
      .at(-1)
    if (target && existsSync(target)) return (pnpmEntry = target)
  }
  throw new Error('pnpm is not on PATH as pnpm.exe or as a pnpm.cmd shim that names its target')
}

/** The command and arguments that start the tool `name` with `args`, without a shell. */
export function toolCommand(name, args) {
  if (!windows || name !== 'pnpm') return [name, args]
  const entry = windowsPnpm()
  return /\.[cm]?js$/i.test(entry) ? [process.execPath, [entry, ...args]] : [entry, args]
}

/** `spawnSync` for a tool; the environment is `toolEnvironment()` unless `options.env` says otherwise. */
export function runTool(name, args, options = {}) {
  try {
    return spawnSync(...toolCommand(name, args), { env: toolEnvironment(), ...options })
  } catch (error) {
    // Report a missing tool as spawnSync reports one, so callers keep one failure path.
    return { status: null, signal: null, stdout: null, stderr: null, error }
  }
}
