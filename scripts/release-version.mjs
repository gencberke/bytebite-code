// Prepares a Beta (X.Y.Z-beta.N) or Stable (X.Y.Z) release version across
// the desktop, the Remote browser and both Cargo locks without committing,
// pushing or publishing.
//
// Usage:
//   pnpm release beta                     next beta (e.g. 0.2.22 -> 0.2.23-beta.1 -> 0.2.23-beta.2)
//   pnpm release beta minor|major|0.3.0   start/continue beta for a chosen base version
//   pnpm release stable                   promote current beta (0.2.23-beta.2 -> 0.2.23) or bump patch
//   pnpm release stable minor|major|0.3.0 set a chosen stable version
//   Add --dry-run to preview without writing files, or --offline to skip remote tag checks.
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { runTool } from './toolchain.mjs'

const VERSION_PATTERN = /^(\d+)\.(\d+)\.(\d+)(?:-beta\.([1-9]\d*))?$/
const BASE_PATTERN = /^(\d+)\.(\d+)\.(\d+)$/

export function parseReleaseVersion(text) {
  const match = VERSION_PATTERN.exec(String(text).trim())
  if (!match) {
    throw new Error(`Invalid release version "${text}". Use X.Y.Z for Stable or X.Y.Z-beta.N (N >= 1) for Beta.`)
  }
  const major = Number(match[1])
  const minor = Number(match[2])
  const patch = Number(match[3])
  const beta = match[4] === undefined ? null : Number(match[4])
  const base = `${major}.${minor}.${patch}`
  return {
    major,
    minor,
    patch,
    beta,
    base,
    channel: beta === null ? 'stable' : 'beta',
    text: beta === null ? base : `${base}-beta.${beta}`
  }
}

export function channelForVersion(text) {
  return parseReleaseVersion(text).channel
}

export function nextReleaseVersion({ current, channel, target, existingVersions = [] }) {
  if (channel !== 'beta' && channel !== 'stable') {
    throw new Error('Specify a channel: `pnpm release beta` or `pnpm release stable`.')
  }
  const cur = parseReleaseVersion(current)
  const known = new Set()
  const stableBases = new Set()
  const maxBetaByBase = new Map()
  for (const raw of existingVersions) {
    if (!VERSION_PATTERN.test(raw)) continue
    const parsed = parseReleaseVersion(raw)
    known.add(parsed.text)
    if (parsed.beta === null) stableBases.add(parsed.base)
    else maxBetaByBase.set(parsed.base, Math.max(maxBetaByBase.get(parsed.base) ?? 0, parsed.beta))
  }

  if (channel === 'stable') {
    let candidate
    if (!target) {
      candidate = cur.beta !== null ? cur.base : `${cur.major}.${cur.minor}.${cur.patch + 1}`
    } else if (target === 'patch') {
      candidate = `${cur.major}.${cur.minor}.${cur.patch + 1}`
    } else if (target === 'minor') {
      candidate = `${cur.major}.${cur.minor + 1}.0`
    } else if (target === 'major') {
      candidate = `${cur.major + 1}.0.0`
    } else {
      if (!BASE_PATTERN.test(target)) {
        throw new Error(`Stable version "${target}" must be X.Y.Z without a -beta suffix.`)
      }
      candidate = target
    }
    if (known.has(candidate)) {
      throw new Error(`Stable version ${candidate} already exists. Pass a higher version explicitly.`)
    }
    return candidate
  }

  // Beta channel
  if (target && VERSION_PATTERN.test(target) && !BASE_PATTERN.test(target)) {
    const explicit = parseReleaseVersion(target)
    if (stableBases.has(explicit.base)) {
      throw new Error(`Stable ${explicit.base} already exists; start Beta on a higher base version.`)
    }
    if (known.has(explicit.text)) {
      throw new Error(`Beta version ${explicit.text} already exists.`)
    }
    return explicit.text
  }

  let base
  if (!target) {
    if (cur.beta !== null && !stableBases.has(cur.base)) {
      base = cur.base
    } else {
      let patch = cur.patch + 1
      while (stableBases.has(`${cur.major}.${cur.minor}.${patch}`)) patch += 1
      base = `${cur.major}.${cur.minor}.${patch}`
    }
  } else if (target === 'patch') {
    base = `${cur.major}.${cur.minor}.${cur.patch + 1}`
  } else if (target === 'minor') {
    base = `${cur.major}.${cur.minor + 1}.0`
  } else if (target === 'major') {
    base = `${cur.major + 1}.0.0`
  } else if (BASE_PATTERN.test(target)) {
    base = target
  } else {
    throw new Error(`Invalid Beta target "${target}". Use patch, minor, major, X.Y.Z or X.Y.Z-beta.N.`)
  }

  if (stableBases.has(base)) {
    throw new Error(`Stable ${base} already exists; start Beta on a higher base version.`)
  }
  const currentForBase = cur.base === base && cur.beta !== null ? cur.beta : 0
  const nextBeta = Math.max(currentForBase, maxBetaByBase.get(base) ?? 0) + 1
  return `${base}-beta.${nextBeta}`
}

export function replaceCargoWorkspaceVersion(text, nextVersion) {
  const section = /^(\[workspace\.package\]\s*$)([\s\S]*?)(?=^\[|(?![\s\S]))/m
  const match = section.exec(text)
  if (!match) throw new Error('Could not find [workspace.package] in Cargo.toml.')
  const updatedBody = match[2].replace(/^version\s*=\s*"[^"]+"/m, `version = "${nextVersion}"`)
  if (updatedBody === match[2]) throw new Error('Could not find version in [workspace.package] of Cargo.toml.')
  return text.slice(0, match.index) + match[1] + updatedBody + text.slice(match.index + match[0].length)
}

export function replaceJsonVersion(text, nextVersion) {
  const updated = text.replace(/^(\s*"version":\s*)"[^"]+"/m, `$1"${nextVersion}"`)
  if (updated === text) throw new Error('Could not find "version" field in JSON file.')
  return updated
}

export function parseReleaseTags(lines) {
  const versions = []
  for (const line of lines) {
    const trimmed = line.trim()
    if (!trimmed) continue
    const tag = trimmed.startsWith('v') ? trimmed.slice(1) : trimmed
    if (VERSION_PATTERN.test(tag)) versions.push(tag)
  }
  return versions
}

function collectExistingVersions(offline) {
  const tags = new Set()
  const addLines = (output) => {
    for (const version of parseReleaseTags(output.split(/\r?\n/))) tags.add(version)
  }
  try {
    addLines(execFileSync('git', ['tag', '--list', 'v*'], { encoding: 'utf8' }))
  } catch {
    // Ignore if git tags cannot be read.
  }
  if (!offline) {
    try {
      const remote = execFileSync('git', ['ls-remote', '--tags', 'origin', 'v*'], {
        encoding: 'utf8',
        timeout: 10000
      })
      for (const line of remote.split(/\r?\n/)) {
        const ref = line.split('\t')[1]?.trim()
        if (!ref || ref.endsWith('^{}')) continue
        const name = ref.replace(/^refs\/tags\//, '')
        if (name.startsWith('v') && VERSION_PATTERN.test(name.slice(1))) tags.add(name.slice(1))
      }
    } catch {
      // Remote lookup is best-effort when offline or without origin access.
    }
    try {
      const gh = execFileSync('gh', ['release', 'list', '--limit', '100', '--json', 'tagName'], {
        encoding: 'utf8',
        timeout: 10000
      })
      for (const entry of JSON.parse(gh)) {
        const name = String(entry?.tagName ?? '')
        if (name.startsWith('v') && VERSION_PATTERN.test(name.slice(1))) tags.add(name.slice(1))
      }
    } catch {
      // GitHub CLI lookup is best-effort.
    }
  }
  return [...tags]
}

const FILES = {
  cargo: 'Cargo.toml',
  desktop: 'apps/desktop/package.json',
  remote: 'apps/remote/package.json',
  transport: 'apps/remote/transport/Cargo.lock',
  tauri: 'apps/desktop/src-tauri/tauri.conf.json'
}

function main(argv) {
  const flags = new Set(argv.filter((arg) => arg.startsWith('--')))
  const positional = argv.filter((arg) => !arg.startsWith('--'))
  if (flags.has('--help') || flags.has('-h') || positional.length === 0) {
    console.log(
      [
        'Usage:',
        '  pnpm release beta [patch|minor|major|X.Y.Z|X.Y.Z-beta.N] [--dry-run] [--offline]',
        '  pnpm release stable [patch|minor|major|X.Y.Z] [--dry-run] [--offline]',
        '',
        'Updates the desktop and Remote browser versions and both Cargo locks.',
        'Does not commit, push or publish.'
      ].join('\n')
    )
    process.exit(positional.length === 0 && !flags.has('--help') && !flags.has('-h') ? 1 : 0)
  }

  const [channel, target] = positional
  const dryRun = flags.has('--dry-run')
  const offline = flags.has('--offline')

  const cargoText = readFileSync(FILES.cargo, 'utf8')
  const desktopText = readFileSync(FILES.desktop, 'utf8')
  const remoteText = readFileSync(FILES.remote, 'utf8')
  const transportText = readFileSync(FILES.transport, 'utf8')
  const tauriText = readFileSync(FILES.tauri, 'utf8')
  const current = JSON.parse(desktopText).version
  const tauriVersion = JSON.parse(tauriText).version
  if (tauriVersion !== current) {
    throw new Error(`Version mismatch: package.json is ${current}, tauri.conf.json is ${tauriVersion}.`)
  }

  const existingVersions = collectExistingVersions(offline)
  const nextVersion = nextReleaseVersion({ current, channel, target, existingVersions })
  const nextCargo = replaceCargoWorkspaceVersion(cargoText, nextVersion)
  const nextDesktop = replaceJsonVersion(desktopText, nextVersion)
  const nextRemote = replaceJsonVersion(remoteText, nextVersion)
  // Only this local path dependency inherits the desktop version. Leave every
  // browser dependency pinned, including on release hosts with no WASM toolchain.
  const wire = /^(name = "bytebite-code-remote-wire"\r?\nversion = )"([^"]+)"$/m
  if (wire.exec(transportText)?.[2] !== current || JSON.parse(remoteText).version !== current)
    throw new Error('Remote browser versions do not match the desktop.')
  const nextTransport = transportText.replace(wire, '$1"' + nextVersion + '"')
  const nextTauri = replaceJsonVersion(tauriText, nextVersion)

  console.log(`${current} -> ${nextVersion} (${channel})`)
  if (dryRun) {
    console.log('Dry run: no files were modified.')
    return
  }

  const previousLock = readFileSync('Cargo.lock')
  try {
    writeFileSync(FILES.cargo, nextCargo)
    // Resolve the workspace lock without fetching sources for unrelated targets.
    const lock = runTool('cargo', ['tree', '--workspace', '--depth', '0', '--offline'], {
      stdio: ['ignore', 'ignore', 'inherit']
    })
    if (lock.status !== 0) throw new Error(`cargo tree failed (${lock.status ?? lock.error}).`)
    writeFileSync(FILES.remote, nextRemote)
    writeFileSync(FILES.transport, nextTransport)
    writeFileSync(FILES.desktop, nextDesktop)
    writeFileSync(FILES.tauri, nextTauri)
  } catch (error) {
    writeFileSync(FILES.cargo, cargoText)
    writeFileSync('Cargo.lock', previousLock)
    writeFileSync(FILES.remote, remoteText)
    writeFileSync(FILES.transport, transportText)
    writeFileSync(FILES.desktop, desktopText)
    writeFileSync(FILES.tauri, tauriText)
    throw error
  }

  console.log('Updated the desktop and Remote browser versions and both Cargo locks.')
  console.log('')
  console.log('Next steps:')
  console.log('  1. Review `git diff` and run `pnpm check --quick`')
  console.log(`  2. Commit and push to main (e.g. "release: Prepare v${nextVersion}")`)
  console.log('  3. Run GitHub Actions -> Prepare desktop release, verify the draft, then Publish release')
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  try {
    main(process.argv.slice(2))
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error))
    process.exit(1)
  }
}
