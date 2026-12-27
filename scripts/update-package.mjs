// Opt-in only. Ordinary development and private packages need no release credentials.
import { createHash } from 'node:crypto'
import { copyFileSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { isAbsolute, join, relative, resolve } from 'node:path'
import { execFileSync } from 'node:child_process'
import { channelForVersion } from './release-version.mjs'

export const linuxPublicKey = 'RWTRMmauX4TWXT8XfqrMkKxOLAkT2B4lMeLQSh2wvNJtAkIcriGIF006'

export function updateBuild(channel, env, source, version) {
  delete env.VITE_RELEASE_CHANNEL
  if (channel === undefined) return []
  if (!['stable', 'beta'].includes(channel)) throw new Error('Use --channel stable or --channel beta.')
  if (version !== undefined) {
    const expected = channelForVersion(version)
    if (expected !== channel) {
      throw new Error(`Version ${version} belongs to ${expected}, not ${channel}.`)
    }
  }
  if (source.dirty) throw new Error('Build distribution packages from a clean checkout.')
  const key = env.TAURI_SIGNING_PRIVATE_KEY
  if (!key || !isAbsolute(key) || !relative(process.cwd(), key).startsWith('..') || !statSync(key).isFile())
    throw new Error('Set TAURI_SIGNING_PRIVATE_KEY to an absolute key path outside the checkout.')
  const pubkey = readFileSync(key + '.pub', 'utf8').trim()
  if (
    process.platform === 'linux' &&
    Buffer.from(pubkey, 'base64').toString().trim().split(/\r?\n/).at(-1) !== linuxPublicKey
  )
    throw new Error('Linux updater public key does not match the release pin.')
  env.VITE_RELEASE_CHANNEL = channel
  return [
    '--config',
    JSON.stringify({
      bundle: { createUpdaterArtifacts: process.platform !== 'linux' },
      plugins: { updater: { pubkey, requireSignedVersion: true, windows: { installMode: 'passive' } } }
    })
  ]
}

export function assetName(triple) {
  switch (triple) {
    case 'aarch64-apple-darwin':
      return 'ByteBite-Code-macos-arm64.app.tar.gz'
    case 'x86_64-apple-darwin':
      return 'ByteBite-Code-macos-x64.app.tar.gz'
    case 'x86_64-pc-windows-msvc':
      return 'ByteBite-Code-windows-x64-setup.exe'
    case 'x86_64-unknown-linux-gnu':
      return 'ByteBite-Code-linux-x64.deb'
    default:
      throw new Error('Unsupported release target: ' + triple)
  }
}

// Only expose the two public release assets and a target-specific checksums file.
export function stageUpdate(record, channel, startedAt) {
  if (channel === undefined) return
  const { source, version, triple, app, installer } = record
  const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()
  if (git('rev-parse', 'HEAD') !== source.commit || git('status', '--porcelain'))
    throw new Error('Source changed during packaging.')
  const file = installer ?? app + '.tar.gz'
  const name = assetName(triple)
  const directory = resolve('artifacts', 'updates', version, channel, triple)
  mkdirSync(directory, { recursive: true })
  const sums = []
  for (const suffix of ['', '.sig']) {
    const input = file + suffix
    const stats = statSync(input)
    if (!stats.size || stats.mtimeMs < startedAt) throw new Error('Missing fresh update asset: ' + input)
    const target = join(directory, name + suffix)
    copyFileSync(input, target)
    sums.push(createHash('sha256').update(readFileSync(target)).digest('hex') + '  ' + name + suffix)
  }
  writeFileSync(join(directory, 'SHA256SUMS-' + triple), sums.join('\n') + '\n')
  console.log(`Ready for GitHub Release v${version} (${channel}, ${source.commit}): ${directory}`)
}
