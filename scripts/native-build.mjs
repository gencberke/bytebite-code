import { spawnSync } from 'node:child_process'
import { mkdir, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'
import { nativeExecutables, stageProcesses } from './process-staging.mjs'
import { sourceChanged, sourceIdentity } from './source-identity.mjs'

// --release builds the release profile instead of debug. --stage then copies the
// built executables to a private staging folder, as the native runner does, and
// writes identity.json beside them for measurements.
const usage = 'Usage: pnpm native:build [--release] [--stage]'
const unknown = process.argv.slice(2).filter((argument) => !['--release', '--stage'].includes(argument))
if (unknown.length) {
  console.error(`Unknown argument '${unknown[0]}'\n${usage}`)
  process.exit(2)
}
const profile = process.argv.includes('--release') ? 'release' : 'debug'
const stage = process.argv.includes('--stage')
const env = {
  ...process.env,
  PATH: `${homedir()}/.cargo/bin:${process.env.PATH}`,
  VITE_SPHYRNA_ACCEPTANCE: '1'
}
const peerPackages = ['sphyrna-provider-test-support', 'sphyrna-codex', 'sphyrna-runtime']
const peerArguments = [
  'build',
  ...peerPackages.flatMap((name) => ['-p', name]),
  '--bins',
  ...(profile === 'release' ? ['--release'] : [])
]
const hostFeatures = ['acceptance']
const hostConfig = 'src-tauri/tauri.acceptance.conf.json'
const hostArguments = [
  '--dir',
  'apps/desktop',
  'tauri',
  'build',
  ...(profile === 'release' ? [] : ['--debug']),
  '--no-bundle',
  '--features',
  hostFeatures.join(','),
  '--config',
  hostConfig
]

const source = stage ? sourceIdentity() : undefined
const peer = spawnSync('cargo', peerArguments, { stdio: 'inherit', env })
if (peer.status !== 0) process.exit(peer.status ?? 1)
const host = spawnSync('pnpm', hostArguments, { stdio: 'inherit', env })
if (host.status !== 0 || !stage) process.exit(host.status ?? 1)

const after = sourceIdentity()
const staged = await stageProcesses(nativeExecutables(profile))
const identity = {
  createdAt: new Date().toISOString(),
  source,
  sourceChangedDuringBuild: sourceChanged(source, after),
  profile,
  packaging: 'none (tauri build --no-bundle)',
  features: {
    'sphyrna-desktop': hostFeatures,
    ...Object.fromEntries(peerPackages.map((name) => [name, ['default']]))
  },
  frontend: { VITE_SPHYRNA_ACCEPTANCE: '1', tauriConfig: `apps/desktop/${hostConfig}` },
  commands: [
    ['cargo', ...peerArguments],
    ['pnpm', ...hostArguments]
  ],
  platform: process.platform,
  arch: process.arch,
  stage: staged
}
await writeFile(join(staged.root, 'identity.json'), JSON.stringify(identity, null, 2))
const record = resolve('artifacts/native-build', identity.createdAt.replaceAll(':', '-'))
await mkdir(record, { recursive: true })
await writeFile(join(record, 'identity.json'), JSON.stringify(identity, null, 2))
await writeFile(resolve('artifacts/native-build/latest-stage.txt'), `${staged.root}\n`)
if (identity.sourceChangedDuringBuild)
  console.log('Warning: files changed during the build. The executables do not describe one exact tree.')
console.log(`Staged ${profile} executables: ${staged.bin}`)
console.log(`Identity: ${join(staged.root, 'identity.json')} (copy in ${record})`)
