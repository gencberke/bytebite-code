// Both platforms use this entry point. Publishing remains a separate owner action.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { runTool } from './toolchain.mjs'
import { nextReleaseVersion, parseReleaseTags } from './release-version.mjs'

const repo = 'gencberke/bytebite-code'
const files = [
  'Cargo.toml',
  'Cargo.lock',
  'apps/desktop/package.json',
  'apps/desktop/src-tauri/tauri.conf.json',
  'apps/remote/package.json',
  'apps/remote/transport/Cargo.lock'
]
const output = (command, ...args) => execFileSync(command, args, { encoding: 'utf8' }).trim()
const git = (...args) => output('git', ...args)
const pnpm = (...args) => {
  const result = runTool('pnpm', args, { stdio: 'inherit' })
  if (result.status !== 0) throw result.error ?? new Error('Failed: pnpm ' + args.join(' '))
}
const version = () => JSON.parse(readFileSync(files[2], 'utf8')).version

function prepare(channel, mode, ...extra) {
  if (!['beta', 'stable'].includes(channel) || ![undefined, '--dry-run', '--push'].includes(mode) || extra.length)
    throw new Error('Usage: pnpm release:prepare beta|stable [--dry-run|--push]')
  if (git('branch', '--show-current') !== 'main' || git('status', '--porcelain'))
    throw new Error('Start on a clean main branch.')
  const base = git('rev-parse', 'HEAD')
  const origin = git('remote', 'get-url', 'origin')
  const remote = () => output('gh', 'api', 'repos/' + repo + '/commits/main', '--jq', '.sha')
  if (
    remote() !== base ||
    output('gh', 'repo', 'view', origin, '--json', 'nameWithOwner', '--jq', '.nameWithOwner') !== repo ||
    git('remote', 'get-url', '--push', '--all', 'origin') !== origin
  )
    throw new Error('Sync main with ' + repo + ' and check the origin push URL first.')
  const releases = output(
    'gh',
    'release',
    'list',
    '-R',
    repo,
    '--limit',
    '100',
    '--json',
    'tagName',
    '--jq',
    '.[].tagName'
  )
  const tags = git('ls-remote', '--tags', '--refs', 'origin', 'v*')
    .split(/\r?\n/)
    .map((line) => line.split('refs/tags/').at(-1))
  const existingVersions = parseReleaseTags([
    ...tags,
    ...releases.split(/\r?\n/),
    ...git('tag', '--list', 'v*').split(/\r?\n/)
  ])
  const next = nextReleaseVersion({ current: version(), channel, existingVersions })
  console.log(`${base}: ${version()} -> ${next}. Prepare all three packages as an unpublished draft.`)
  if (mode !== '--push') return

  if (!readFileSync(`apps/desktop/releases/${next}.md`, 'utf8').trim())
    throw new Error(`Write release notes in apps/desktop/releases/${next}.md first.`)
  pnpm('release', channel)
  if (version() !== next) throw new Error('Release selection changed. Inspect the working tree.')
  git('add', '--', ...files)
  const tree = git('write-tree')
  if (
    git('diff', '--cached', '--name-only')
      .split(/\r?\n/)
      .some((path) => !files.includes(path))
  )
    throw new Error('Unexpected staged changes.')
  console.log(git('diff', '--cached'))
  pnpm('check', '--quick', '--dry-run')
  pnpm('check', '--quick')
  if (git('write-tree') !== tree || git('rev-parse', 'HEAD') !== base || git('diff', '--name-only'))
    throw new Error('Source changed during checks.')
  git('commit', '-m', 'release: Prepare v' + next, '--', ...files)
  const sha = git('rev-parse', 'HEAD')
  if (
    git('rev-parse', 'HEAD^{tree}') !== tree ||
    git('rev-parse', 'HEAD^') !== base ||
    git('status', '--porcelain') ||
    git('branch', '--show-current') !== 'main'
  )
    throw new Error('Unexpected commit or checkout. Inspect before pushing.')
  git('push', 'origin', sha + ':refs/heads/main')
  if (remote() !== sha) throw new Error('Remote main changed. Check the pushed commit before dispatch.')
  console.log(
    output('gh', 'workflow', 'run', 'desktop-release.yml', '-R', repo, '--ref', 'main', '-f', 'candidate=' + sha)
  )
  console.log('Wait for all jobs and review the draft. Nothing was published.')
}

try {
  prepare(...process.argv.slice(2))
} catch (error) {
  console.error(error.message)
  process.exitCode = 1
}
