// Disposable Homebrew fixture. The app discovers this installer from its normal cask layout.
import { appendFile, readFile, rename, symlink, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { setTimeout } from 'node:timers/promises'

const [prefix, ...args] = process.argv.slice(2)
const control = join(prefix, 'control')
const config = JSON.parse(await readFile(join(control, 'casks.json'), 'utf8'))
const [task, ...flags] = args
const cask = flags.at(-1)
await appendFile(join(control, 'brew.jsonl'), `${JSON.stringify({ task, cask, args, pid: process.pid })}\n`)

if (task === '--prefix' && !flags.length) {
  process.stdout.write(`${prefix}\n`)
} else if (task === 'info' && flags.includes('--json=v2') && flags.includes('--cask') && config[cask]) {
  const mode = await readFile(join(control, 'mode'), 'utf8')
  if (mode === 'offline') {
    process.stderr.write('Scripted installer could not reach its registry.\n')
    process.exitCode = 1
  } else {
    process.stdout.write(`${JSON.stringify({ casks: [{ token: cask, version: config[cask].latest }] })}\n`)
  }
} else if (task === 'upgrade' && flags.includes('--cask') && config[cask]) {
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
      const link = join(prefix, 'bin', executable)
      const next = join(dirname(link), `${executable}.next`)
      await symlink(join(prefix, 'Caskroom', cask, latest, executable), next)
      await rename(next, link)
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
