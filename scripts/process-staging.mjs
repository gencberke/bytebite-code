import { copyFile, cp, lstat, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { createHash } from 'node:crypto'
import { basename, join, relative, resolve } from 'node:path'
import { tmpdir } from 'node:os'

// The host and the external processes it starts, as the native builder leaves them.
export const nativeExecutables = (profile, targetDirectory = 'target') =>
  [
    'sphyrna-desktop',
    'sphyrna-fake-provider',
    'sphyrna-runtime-launcher',
    'sphyrna-scripted-codex',
    'sphyrna-scripted-claude'
  ].map((name) => resolve(targetDirectory, profile, name))

// launchd does not inherit the calling app's Documents-folder permission.
// Keep generated executables and disposable test data in a short private path;
// short paths also keep the runtime's Unix socket names within macOS limits.
export async function stageProcesses(paths) {
  const root = await mkdtemp(join(process.platform === 'darwin' ? '/private/tmp' : tmpdir(), 'sphyrna-'))
  try {
    const bin = join(root, 'bin')
    const temporary = join(root, 'tmp')
    await mkdir(bin)
    await mkdir(temporary)
    const binaries = []
    for (const source of paths) {
      const staged = join(bin, basename(source))
      await copyFile(source, staged)
      const hash = async (path) =>
        createHash('sha256')
          .update(await readFile(path))
          .digest('hex')
      const sha256 = await hash(source)
      if (sha256 !== (await hash(staged))) throw new Error(`Staged executable differs: ${source}`)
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
  await rm(stage.root, { recursive: true, force: true })
}

// A deliberately killed host leaves transport socket inodes after its owned
// job has been released. They have no copyable payload; retain their names and
// every regular fixture before removing this stage.
export async function preserveFixtures(stage, destination) {
  const sockets = []
  await cp(stage.temporary, destination, {
    recursive: true,
    filter: async (source) => {
      if ((await lstat(source)).isSocket()) {
        sockets.push(relative(stage.temporary, source))
        return false
      }
      return true
    }
  })
  await writeFile(join(destination, 'transport-sockets.json'), JSON.stringify(sockets.sort(), null, 2))
}
