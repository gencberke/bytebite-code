import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'

function git(...args) {
  const result = spawnSync('git', args, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 })
  if (result.status !== 0) throw new Error(`Could not identify the source tree: ${result.error ?? result.stderr}`)
  return result.stdout
}

/** The commit plus tracked changes and the contents of untracked files. */
export function sourceIdentity() {
  const changes = git('status', '--porcelain')
  const hash = createHash('sha256')
    .update(changes)
    .update(git('diff', '--binary', '--no-ext-diff', '--no-textconv', 'HEAD'))
  for (const path of git('ls-files', '--others', '--exclude-standard', '-z').split('\0').filter(Boolean)) {
    hash.update(path)
    try {
      hash.update(readFileSync(path))
    } catch (error) {
      // Removal between listing and reading already changes the identity.
      if (error.code !== 'ENOENT') throw error
    }
  }
  return {
    commit: git('rev-parse', 'HEAD').trim(),
    uncommittedFiles: changes.split('\n').filter(Boolean).length,
    uncommittedSha256: hash.digest('hex')
  }
}

/** Prefer the commit in the index. Before staging, include untracked files and both sides of renames. */
export function changedPaths() {
  const list = (output) => output.split('\0').filter(Boolean)
  const staged = list(git('diff', '--cached', '--name-only', '--no-renames', '-z'))
  if (staged.length) return { staged: true, paths: staged }
  return {
    staged: false,
    paths: [
      ...list(git('diff', '--name-only', '--no-renames', '-z')),
      ...list(git('ls-files', '--others', '--exclude-standard', '-z'))
    ]
  }
}

export function committedFile(base, path) {
  return git('show', '--end-of-options', base + ':' + path)
}

/** Compare the current preview sources (including untracked files) with a commit. */
export function pathsSince(base) {
  const revision = git('rev-parse', '--verify', '--end-of-options', base + '^{commit}').trim()
  return [
    ...git('diff', '--name-only', '--no-renames', '-z', revision, '--').split('\0').filter(Boolean),
    ...git('ls-files', '--others', '--exclude-standard', '-z').split('\0').filter(Boolean)
  ]
}

export function sourceChanged(before, after) {
  return before.commit !== after.commit || before.uncommittedSha256 !== after.uncommittedSha256
}
