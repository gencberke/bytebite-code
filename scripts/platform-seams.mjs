import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { CONFINED_LATER, SEAMS, TESTS_OF_ONE_PLATFORM } from './platform-seam-list.mjs'

// Rust code differs by operating system only inside a platform seam
// (docs/workflows/platform-maintenance.md#platform-seams). This check finds every Rust
// file that names a platform and requires it to be on one of three lists:
// a seam, production code still to be confined to one, or a test that covers
// one platform's mechanism. A platform named anywhere else fails, so the
// lists cannot grow by accident, and a listed file that no longer names a
// platform fails too, so they shrink as the code is confined.

const PREDICATE = /\b(unix|windows|target_os|target_family|target_env|target_vendor)\b/
const PLATFORM_PATH = /\b(?:os::(?:unix|windows|macos|linux|fd)|libc|rustix|windows_sys|windows|objc2\w*|block2)::/

/** The text between a `cfg(` and its matching parenthesis, for each one on the line. */
function* conditions(line) {
  for (const match of line.matchAll(/\bcfg(?:_attr)?!?\s*\(/g)) {
    let depth = 1
    let end = match.index + match[0].length
    while (end < line.length && depth > 0) {
      if (line[end] === '(') depth++
      else if (line[end] === ')') depth--
      end++
    }
    yield line.slice(match.index + match[0].length, depth === 0 ? end - 1 : end)
  }
}

/**
 * Where a Rust source names a platform: a conditional on the operating system
 * or a path into a platform's own library. Comments do not count.
 */
export function platformMarkers(source) {
  const markers = []
  const lines = source.split('\n')
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index].replace(/(^|\s)\/\/.*$/, '$1')
    const named = [...conditions(line)].some((condition) => PREDICATE.test(condition)) || PLATFORM_PATH.test(line)
    if (named) markers.push({ line: index + 1, text: line.trim() })
  }
  return markers
}

/**
 * `sources` maps each Rust path to its text. Returns the problems, empty when
 * every platform marker is in a listed file and no ledger entry is stale.
 */
export function checkPlatformSeams(sources, lists) {
  const seams = new Set(lists.seams.flatMap((seam) => seam.files))
  const testGatesOnly = new Set(
    lists.testsOfOnePlatform.filter((group) => group.testGatesOnly).flatMap((group) => group.files)
  )
  const ledgers = [
    ['production code to be confined later', new Set(lists.confinedLater.map((entry) => entry.file))],
    ["tests of one platform's mechanism", new Set(lists.testsOfOnePlatform.flatMap((group) => group.files))]
  ]
  const listed = [...seams, ...ledgers.flatMap(([, files]) => [...files])]
  const problems = []
  for (const file of listed.filter((file, index) => listed.indexOf(file) !== index))
    problems.push(`${file} is listed more than once`)
  for (const file of new Set(listed)) if (!sources.has(file)) problems.push(`${file} is listed but does not exist`)
  for (const [file, source] of sources) {
    const markers = platformMarkers(source)
    const known = seams.has(file) || ledgers.some(([, files]) => files.has(file))
    // A gated test module in a view must not exempt that view's production code.
    const outside = testGatesOnly.has(file)
      ? markers.find(({ text }) => !/^#\[cfg\(all\(test,\s*.+\)\)\]$/.test(text))
      : !known && markers[0]
    if (outside)
      problems.push(
        `${file}:${outside.line} names a platform outside a platform seam: ${outside.text}\n` +
          '    Move the difference behind a seam, or list the file in scripts/platform-seam-list.mjs with its reason.'
      )
    for (const [name, files] of ledgers)
      if (files.has(file) && !markers.length)
        problems.push(`${file} no longer names a platform; remove it from "${name}" in scripts/platform-seam-list.mjs`)
  }
  return problems
}

function rustSources() {
  // Tracked files and new ones not ignored: a file is checked before its first commit.
  const listed = spawnSync(
    'git',
    [
      'ls-files',
      '-z',
      '--cached',
      '--others',
      '--exclude-standard',
      '--',
      'crates',
      'apps/desktop/src-tauri',
      'apps/native',
      'apps/native-page',
      'services/remote',
      'apps/remote/transport/src'
    ],
    {
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024
    }
  )
  if (listed.error || listed.status !== 0) throw new Error(`git ls-files failed: ${listed.error ?? listed.stderr}`)
  const sources = new Map()
  for (const file of listed.stdout.split('\0').filter((path) => path.endsWith('.rs'))) {
    try {
      sources.set(file, readFileSync(file, 'utf8'))
    } catch (error) {
      // Deleted in the working tree and not yet staged.
      if (error.code !== 'ENOENT') throw error
    }
  }
  return sources
}

function main() {
  const sources = rustSources()
  if (process.argv.includes('--list')) {
    for (const [file, source] of sources) {
      const markers = platformMarkers(source)
      if (markers.length) console.log(`${String(markers.length).padStart(4)}  ${file}`)
    }
    return
  }
  const problems = checkPlatformSeams(sources, {
    seams: SEAMS,
    confinedLater: CONFINED_LATER,
    testsOfOnePlatform: TESTS_OF_ONE_PLATFORM
  })
  if (problems.length) throw new Error(problems.map((problem) => `  ${problem}`).join('\n'))
  console.log(
    `Platform seams passed: ${SEAMS.reduce((count, seam) => count + seam.files.length, 0)} seam files, ` +
      `${CONFINED_LATER.length} to confine later, ` +
      `${TESTS_OF_ONE_PLATFORM.reduce((count, group) => count + group.files.length, 0)} test files of one platform.`
  )
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    main()
  } catch (error) {
    console.error(`Platform seam check failed:\n${error.message}`)
    process.exitCode = 1
  }
}
