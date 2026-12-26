import { constants, createReadStream } from 'node:fs'
import { copyFile, cp, lstat, mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { createHash } from 'node:crypto'
import { basename, join, relative, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { executableName } from './toolchain.mjs'

// The host and the external processes it starts, as the native builder leaves them.
const NATIVE_EXECUTABLE_NAMES = [
  'bytebite-code-desktop',
  'bytebite-code-fake-provider',
  'bytebite-code-launcher',
  'bytebite-code-scripted-codex',
  'bytebite-code-scripted-claude',
  'bytebite-code-scripted-antigravity',
  'bytebite-code-scripted-opencode',
  // Windows starts only native executables, so the Claude wire recorder is
  // one there; macOS runs the Python script with the same behavior.
  ...(process.platform === 'win32' ? ['bytebite-code-wire-recorder'] : [])
].map(executableName)
export const nativeExecutables = (profile, targetDirectory = 'target') =>
  NATIVE_EXECUTABLE_NAMES.map((name) => resolve(targetDirectory, profile, name))

/** Validate a retained release build before copying any executable into the run's own stage. */
export async function stageAcceptanceRelease(directory) {
  const root = resolve(directory)
  const identityPath = join(root, 'identity.json')
  let identity
  try {
    identity = JSON.parse(await readFile(identityPath, 'utf8'))
  } catch (error) {
    throw new Error(`The stage ${root} has no readable identity.json (${error.message})`, { cause: error })
  }
  if (identity?.profile !== 'release') throw new Error(`The stage ${root} must have the release profile`)
  const host = identity.features?.['bytebite-code-desktop']
  if (
    identity.targetDirectory !== 'target' ||
    !Array.isArray(host) ||
    host.length !== 1 ||
    host[0] !== 'acceptance' ||
    identity.frontend?.VITE_BYTEBITE_CODE_ACCEPTANCE !== '1' ||
    identity.frontend?.tauriConfig !== 'apps/desktop/src-tauri/tauri.acceptance.conf.json'
  )
    throw new Error(`The stage ${root} must be a normal acceptance build; use pnpm native:build --release --stage`)

  const records = identity.stage?.binaries
  if (!Array.isArray(records) || records.length !== NATIVE_EXECUTABLE_NAMES.length)
    throw new Error(`The identity record of ${root} must list every acceptance executable`)
  const hashes = new Map()
  for (const record of records) {
    const name = typeof record?.staged === 'string' ? basename(record.staged) : ''
    if (!NATIVE_EXECUTABLE_NAMES.includes(name) || hashes.has(name))
      throw new Error(`Unexpected or duplicate executable '${name}' in the identity record of ${root}`)
    if (typeof record.sha256 !== 'string' || !/^[a-f0-9]{64}$/.test(record.sha256))
      throw new Error(`Invalid SHA-256 for ${name} in the identity record of ${root}`)
    hashes.set(name, record.sha256)
  }
  // Read from the requested root so a relocated stage cannot silently reuse the builder's paths.
  const stage = await stageProcesses(
    NATIVE_EXECUTABLE_NAMES.map((name) => join(root, 'bin', name)),
    hashes
  )
  return { ...stage, selectedBuild: { identityPath, identity } }
}

// Bound memory even when checking a large debug host or many test binaries.
export async function fileSha256(path) {
  const hash = createHash('sha256')
  for await (const chunk of createReadStream(path)) hash.update(chunk)
  return hash.digest('hex')
}

// launchd does not inherit the calling app's Documents-folder permission.
// Keep generated executables and disposable test data in a short private path;
// short paths also keep the runtime's Unix socket names within macOS limits.
export async function stageProcesses(paths, expectedHashes) {
  // Windows TEMP may use an 8.3 alias while providers return the full path.
  const parent = process.platform === 'darwin' ? '/private/tmp' : tmpdir()
  const root = await mkdtemp(join(process.platform === 'win32' ? await realpath(parent) : parent, 'bbc-'))
  try {
    const bin = join(root, 'bin')
    const temporary = join(root, 'tmp')
    await mkdir(bin)
    await mkdir(temporary)
    const binaries = []
    for (const source of paths) {
      const name = basename(source)
      const staged = join(bin, name)
      // Independent copies share disk blocks where supported. Node otherwise makes a regular copy.
      await copyFile(source, staged, constants.COPYFILE_FICLONE)
      const sha256 = await fileSha256(staged)
      if (sha256 !== (await fileSha256(source))) throw new Error(`Staged executable differs: ${source}`)
      if (expectedHashes && sha256 !== expectedHashes.get(name))
        throw new Error(`Staged executable ${source} differs from its identity record`)
      binaries.push({ source, staged, sha256 })
    }
    return { root, bin, temporary, binaries }
  } catch (error) {
    try {
      await rm(root, { recursive: true, force: true })
    } catch (cleanupError) {
      console.error('Failed to remove incomplete process stage', cleanupError)
    }
    throw error
  }
}

export async function cleanupStage(stage) {
  // WebView2 can release its last temporary file just after the host exits.
  await rm(stage.root, { recursive: true, force: true, maxRetries: 6, retryDelay: 300 })
}

// A deliberately killed host leaves transport socket inodes after its owned
// job has been released. They have no copyable payload; retain their names and
// every regular fixture before removing this stage.
export async function preserveFixtures(stage, destination) {
  const sockets = []
  const links = []
  await cp(stage.temporary, destination, {
    recursive: true,
    mode: constants.COPYFILE_FICLONE,
    filter: async (source) => {
      const metadata = await lstat(source)
      // Git read contexts may still contain junctions after host shutdown.
      // Never copy their targets or recreate links into a disposable stage.
      if (process.platform === 'win32' && metadata.isSymbolicLink()) {
        links.push(relative(stage.temporary, source))
        return false
      }
      if (metadata.isSocket()) {
        sockets.push(relative(stage.temporary, source))
        return false
      }
      return true
    }
  })
  if (links.length) await writeFile(join(destination, 'omitted-links.json'), JSON.stringify(links.sort(), null, 2))
  await writeFile(join(destination, 'transport-sockets.json'), JSON.stringify(sockets.sort(), null, 2))
}
