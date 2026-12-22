// Disposable Homebrew and npm fixtures, discovered from their normal install layouts.
import { appendFile, readFile, rename, symlink, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { setTimeout } from 'node:timers/promises'

const npm = process.platform === 'win32'
const prefix = npm ? dirname(import.meta.dirname) : process.argv[2]
const args = process.argv.slice(npm ? 2 : 3)
const control = join(prefix, 'control')
const config = JSON.parse(await readFile(join(control, 'releases.json'), 'utf8'))
const [command, ...flags] = args
const task = npm ? ({ view: 'info', install: 'upgrade' }[command] ?? command) : command
const target = command === 'view' ? flags[0] : flags.at(-1)
const cask = npm
  ? {
      '@openai/codex@latest': 'codex',
      '@anthropic-ai/claude-code@latest': config['claude-code@latest'] ? 'claude-code@latest' : 'claude-code'
    }[target]
  : target
const root = flags[flags.indexOf('--prefix') + 1]
const local = flags.includes('--prefix') && (root === prefix || root === join(prefix, 'manual'))
await appendFile(join(control, 'installer.jsonl'), `${JSON.stringify({ task, cask, args, pid: process.pid })}\n`)

if (npm && task === 'root' && local) {
  process.stdout.write(join(root, 'node_modules') + '\n')
} else if (npm && task === '--version') {
  process.stdout.write('11.16.0\n')
} else if (task === '--prefix' && !flags.length) {
  process.stdout.write(`${prefix}\n`)
} else if (
  task === 'info' &&
  (npm
    ? flags.includes('--json') && flags[1] === 'version'
    : flags.includes('--json=v2') && flags.includes('--cask')) &&
  config[cask]
) {
  const mode = await readFile(join(control, 'mode'), 'utf8')
  if (mode === 'offline') {
    process.stderr.write('Scripted installer could not reach its registry.\n')
    process.exitCode = 1
  } else {
    process.stdout.write(
      `${JSON.stringify(npm ? config[cask].latest : { casks: [{ token: cask, version: config[cask].latest }] })}\n`
    )
  }
} else if (
  task === 'upgrade' &&
  (npm ? local && root === prefix && flags.includes('-g') : flags.includes('--cask')) &&
  config[cask]
) {
  const { installed, latest, executable } = config[cask]
  process.stdout.write(`==> Upgrading ${cask} ${installed} -> ${latest}\n`)
  const phase = await readFile(join(control, 'mode'), 'utf8')
  if (phase === 'fail') {
    process.stderr.write('Error: codex: Failed to download resource "codex"\n')
    process.exitCode = 12
  } else if (phase === 'hold' || phase === 'complete') {
    const gate = join(control, 'mode')
    const expires = Date.now() + 60_000
    while ((await readFile(gate, 'utf8')) === 'hold' && Date.now() < expires) await setTimeout(50)
    if ((await readFile(gate, 'utf8')) === 'complete') {
      if (!npm) {
        const link = join(prefix, 'bin', executable)
        const next = join(dirname(link), `${executable}.next`)
        await symlink(join(prefix, 'Caskroom', cask, latest, executable), next)
        await rename(next, link)
      }
      await writeFile(join(control, cask === 'codex' ? 'swapped' : 'swapped-claude'), latest)
    } else {
      process.stderr.write('Scripted update was not released.\n')
      process.exitCode = 13
    }
  } else if (phase === 'unverified') {
    await writeFile(join(control, 'version-unavailable'), '')
  } else if (phase !== 'unchanged') {
    process.stderr.write('Unexpected scripted upgrade request.\n')
    process.exitCode = 14
  }
} else {
  process.stderr.write(`Unexpected arguments to the scripted installer: ${args.join(' ')}\n`)
  process.exitCode = 15
}
