import { spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { mkdir, mkdtemp, readFile, writeFile, copyFile, cp, link, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { basename, resolve, join } from 'node:path'
import { createHash } from 'node:crypto'
import {
  stageProcesses,
  stageAcceptanceRelease,
  cleanupStage,
  preserveFixtures,
  nativeExecutables
} from './process-staging.mjs'
import { sourceChanged, sourceIdentity } from './source-identity.mjs'
import { NATIVE_USAGE, parseNativeArguments } from './native-arguments.mjs'
import { environmentWith, executableName, runTool, temporaryEnvironment } from './toolchain.mjs'
import { busyWebdriverPorts, describeBusyPorts } from '../tests/native/webdriver-ports.mjs'

let nativeArguments
try {
  nativeArguments = parseNativeArguments(process.argv.slice(2))
} catch (error) {
  console.error(`${error.message}\n${NATIVE_USAGE}`)
  process.exit(2)
}

// pbpaste and pbcopy transcode through the caller's locale. Without a UTF-8
// one they turn non-ASCII clipboard text into "?", which fails every copy
// check and damages the clipboard the cases put back. Agent shells often have none.
if (!/utf-?8/i.test(process.env.LC_ALL || process.env.LC_CTYPE || process.env.LANG || ''))
  process.env.LC_ALL = 'en_US.UTF-8'
// Exit codes: 0 passed, 1 failed, 3 nothing failed but physical input was not exercised.
const UNVERIFIED_EXIT = 3
const selectedCase = process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : undefined
const installedQuestions = process.argv.includes('--installed-questions')
if (/^A[1346]$/.test(selectedCase ?? '')) {
  console.error(
    `${selectedCase} was retired; its Codex replacements are C1-stream, C5-reported, C5-silent-exit and C6-menu`
  )
  process.exit(2)
}
if (installedQuestions && (!process.argv.includes('--live') || !['codex', 'claude'].includes(selectedCase)))
  throw new Error('Installed questions require --live --case codex or --live --case claude')
if (process.argv.includes('--installed-titles')) {
  if (!process.argv.includes('--live') || !['codex', 'claude'].includes(selectedCase))
    throw new Error('Installed titles require --live --case codex or --live --case claude')
}
if (
  /^(WML?-(Codex|Claude)|WML-Claude-restrictions)$/.test(selectedCase ?? '') &&
  !process.argv.includes('--work-modes')
)
  process.argv.push('--work-modes')
if (selectedCase?.startsWith('WML-') && !process.argv.includes('--live')) process.argv.push('--live')
if (/^PH[1-9]$/.test(selectedCase ?? '') && !process.argv.includes('--paged-history'))
  process.argv.push('--paged-history')
if (selectedCase?.startsWith('PJ') && !process.argv.includes('--projects')) process.argv.push('--projects')
if (/^(LT|T)\d/.test(selectedCase ?? '') && !process.argv.includes('--continuation'))
  process.argv.push('--continuation')
if (selectedCase?.startsWith('N') && !process.argv.includes('--foundation')) process.argv.push('--foundation')
// Without its suite a selected case would run next to every other suite in full.
if (/^C\d/.test(selectedCase ?? '') && !process.argv.includes('--codex') && !process.argv.includes('--live'))
  process.argv.push('--codex')
if (/^H\d/.test(selectedCase ?? '') && !process.argv.includes('--history')) process.argv.push('--history')
if (/^A[GL]\d/.test(selectedCase ?? '') && !process.argv.includes('--antigravity')) process.argv.push('--antigravity')
if (/^AL\d/.test(selectedCase ?? '') && !process.argv.includes('--live')) process.argv.push('--live')

if (!process.argv.includes('--runner')) {
  const run = resolve('artifacts/native', new Date().toISOString().replaceAll(':', '-'))
  const installedTitles = process.argv.includes('--installed-titles')
  const source = sourceIdentity()
  const reusedBuild = process.argv.includes('--built')
  const profile = process.argv.includes('--release') ? 'release' : 'debug'
  const recordSource = (after) => {
    const changed = after ? sourceChanged(source, after) : null
    writeFileSync(
      join(run, 'source.json'),
      JSON.stringify({ source, sourceChangedDuringRun: changed, reusedBuild, profile }, null, 2)
    )
    if (changed)
      console.log('Warning: files changed during native acceptance. The result does not describe one exact tree.')
  }
  await mkdir(run, { recursive: true })
  recordSource()
  await writeFile(resolve('artifacts/native/latest-run.txt'), `${run}\n`)
  await writeFile(
    join(run, 'results.json'),
    JSON.stringify(
      {
        // Replaced by the runner. "unverified" is reserved for physical input that was not exercised.
        status: 'running',
        suite: installedQuestions
          ? 'installed-questions'
          : process.argv.includes('--holistic')
            ? 'holistic'
            : installedTitles || process.argv.includes('--work-modes')
              ? installedTitles
                ? 'installed-titles'
                : 'work-modes'
              : process.argv.includes('--claude')
                ? process.argv.includes('--live')
                  ? 'live-claude'
                  : 'claude'
                : process.argv.includes('--antigravity')
                  ? process.argv.includes('--live')
                    ? 'live-antigravity'
                    : 'antigravity'
                  : process.argv.includes('--paged-history')
                    ? 'paged-history'
                    : process.argv.includes('--ui-parity')
                      ? 'ui-parity'
                      : process.argv.includes('--ui-focus')
                        ? 'ui-focus'
                        : process.argv.includes('--projects')
                          ? 'projects'
                          : process.argv.includes('--continuation')
                            ? 'continuation'
                            : process.argv.includes('--foundation')
                              ? 'foundation'
                              : process.argv.includes('--live')
                                ? 'live-codex'
                                : process.argv.includes('--codex')
                                  ? 'codex'
                                  : 'deterministic'
      },
      null,
      2
    )
  )
  // A stopped run ends through the same exit path, so its record is closed too.
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => process.exit(130))
  // Whatever ends this process, a record still saying "running" is a failed run.
  process.on('exit', () => {
    const file = join(run, 'results.json')
    let open = false
    try {
      open = JSON.parse(readFileSync(file, 'utf8')).status === 'running'
    } catch {
      open = true
    }
    if (open)
      writeFileSync(
        file,
        JSON.stringify({ status: 'failed', error: 'The native run ended without recording a result' }, null, 2)
      )
    recordSource(sourceIdentity())
  })
  // A leftover app or driver on a WebDriver port would fail every case in turn; stop before the first.
  const busyPorts = await busyWebdriverPorts()
  if (busyPorts.length) {
    const error = describeBusyPorts(busyPorts)
    await writeFile(join(run, 'results.json'), JSON.stringify({ status: 'failed', error, busyPorts }, null, 2))
    console.error(`Native acceptance FAILED: ${error}`)
    process.exit(1)
  }
  if (!reusedBuild) {
    console.log('Building native acceptance application')
    const build = runTool('pnpm', ['native:build', ...(profile === 'release' ? ['--release'] : [])], {
      env: process.env,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024
    })
    await writeFile(join(run, 'build.log'), `${build.stdout ?? ''}${build.stderr ?? ''}${build.error ?? ''}`)
    if (build.status !== 0) {
      await writeFile(
        join(run, 'results.json'),
        JSON.stringify({ status: 'failed', error: 'Native build failed' }, null, 2)
      )
      console.error(`Native build failed: ${run}/build.log`)
      process.exit(build.status ?? 1)
    }
  }
  const selectedStage = nativeArguments.options['--stage']
  const stage = selectedStage
    ? await stageAcceptanceRelease(selectedStage).catch(async (reason) => {
        const error = reason.message
        await writeFile(join(run, 'results.json'), JSON.stringify({ status: 'failed', error }, null, 2))
        console.error(`Native acceptance FAILED: ${error}`)
        process.exit(1)
      })
    : await stageProcesses(nativeExecutables(profile))
  const stagedRun = join(stage.root, 'run')
  let result
  let failure
  try {
    await mkdir(stagedRun)
    let host = join(stage.bin, executableName('bytebite-code-desktop'))
    let pickerEnv = {}
    if (process.env.BYTEBITE_CODE_MANUAL_PICKER === '1') {
      const bundle = join(stage.root, 'ByteBite Code Acceptance.app')
      const contents = join(bundle, 'Contents')
      const macos = join(contents, 'MacOS')
      await mkdir(macos, { recursive: true })
      await copyFile('tests/fixtures/native/Info.plist', join(contents, 'Info.plist'))
      for (const binary of stage.binaries) {
        const wrapped = join(macos, basename(binary.staged))
        await link(binary.staged, wrapped)
        const wrappedHash = createHash('sha256')
          .update(await readFile(wrapped))
          .digest('hex')
        if (wrappedHash !== binary.sha256) throw new Error(`Wrapped executable differs: ${binary.source}`)
        binary.wrapped = wrapped
      }
      host = join(macos, 'bytebite-code-desktop')
      const request = resolve('artifacts/native/picker-request.json')
      const response = resolve('artifacts/native/picker-response.json')
      await rm(request, { force: true })
      await rm(response, { force: true })
      pickerEnv = {
        BYTEBITE_CODE_PICKER_REQUEST: request,
        BYTEBITE_CODE_PICKER_RESPONSE: response,
        BYTEBITE_CODE_PICKER_BUNDLE: bundle
      }
      stage.wrapper = {
        bundle,
        infoPlist: 'tests/fixtures/native/Info.plist',
        infoSha256: createHash('sha256')
          .update(await readFile(join(contents, 'Info.plist')))
          .digest('hex')
      }
    }
    await writeFile(join(run, 'staging.json'), JSON.stringify(stage, null, 2))
    console.log(
      `Running ${process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : process.argv.includes('--holistic') ? 'holistic journeys' : process.argv.includes('--work-modes') ? (process.argv.includes('--live') ? 'WML-Codex and WML-Claude' : 'WM-Codex and WM-Claude') : process.argv.includes('--claude') ? (process.argv.includes('--live') ? 'CL1–CL7' : 'CS1–CS10') : process.argv.includes('--antigravity') ? (process.argv.includes('--live') ? 'AL1–AL6' : 'AG1–AG2') : process.argv.includes('--paged-history') ? 'PH1–PH9 native cases' : process.argv.includes('--projects') ? 'PJ1–PJ7 and migration' : process.argv.includes('--continuation') ? (process.argv.includes('--live') ? 'LT1–LT2' : 'T1–T8') : process.argv.includes('--ui-parity') ? 'UI parity captures' : process.argv.includes('--ui-focus') ? 'F1–F6' : process.argv.includes('--foundation') ? 'N1–N5 and N7' : process.argv.includes('--history') ? (process.argv.includes('--live') ? 'H6' : 'H1–H5') : process.argv.includes('--live') ? 'L1–L4' : process.argv.includes('--codex') ? 'C1–C7' : 'C1–C7, H1–H5, N1–N5, N7, PH1–PH9, T1–T8, PJ1–PJ7, controls, M1 closeout, CS1–CS10, AG1–AG2, WM and test-adapter A2/A5'} in native ${process.platform === 'win32' ? 'WebView2' : 'WebKit'}`
    )
    result = spawnSync(
      process.execPath,
      [
        import.meta.filename,
        '--runner',
        stagedRun,
        '--binary',
        host,
        ...(process.argv.includes('--live') ? ['--live'] : process.argv.includes('--codex') ? ['--codex'] : []),
        ...(installedTitles ? ['--installed-titles'] : []),
        ...(installedQuestions ? ['--installed-questions'] : []),
        ...(process.argv.includes('--work-modes') ? ['--work-modes'] : []),
        ...(process.argv.includes('--holistic') ? ['--holistic'] : []),
        ...(process.argv.includes('--claude') ? ['--claude'] : []),
        ...(process.argv.includes('--antigravity') ? ['--antigravity'] : []),
        ...(process.argv.includes('--history') ? ['--history'] : []),
        ...(process.argv.includes('--foundation') ? ['--foundation'] : []),
        ...(process.argv.includes('--continuation') ? ['--continuation'] : []),
        ...(process.argv.includes('--projects') ? ['--projects'] : []),
        ...(process.argv.includes('--ui-focus') ? ['--ui-focus'] : []),
        ...(process.argv.includes('--ui-parity') ? ['--ui-parity'] : []),
        ...(process.argv.includes('--paged-history') ? ['--paged-history'] : []),
        ...(process.argv.includes('--case') ? ['--case', process.argv[process.argv.indexOf('--case') + 1]] : [])
      ],
      {
        encoding: 'utf8',
        maxBuffer: 64 * 1024 * 1024,
        env: environmentWith(process.env, { ...pickerEnv, ...temporaryEnvironment(stage.temporary) })
      }
    )
    await cp(stagedRun, run, { recursive: true })
    await writeFile(join(run, 'webdriver.log'), `${result.stdout ?? ''}${result.stderr ?? ''}${result.error ?? ''}`)
    await preserveFixtures(stage, join(run, 'fixtures'))
  } catch (error) {
    failure = error
    throw error
  } finally {
    try {
      await cleanupStage(stage)
      await writeFile(join(run, 'staging-cleanup.json'), JSON.stringify({ root: stage.root, removed: true }, null, 2))
    } catch (cleanupError) {
      console.error('Native staging cleanup failed', cleanupError)
      if (!failure && result?.status === 0) {
        // The command exits nonzero for this, so the record must not say passed.
        await writeFile(
          join(run, 'results.json'),
          JSON.stringify(
            {
              ...JSON.parse(await readFile(join(run, 'results.json'), 'utf8')),
              status: 'failed',
              error: `Cases finished, but staging cleanup failed: ${cleanupError.message}`
            },
            null,
            2
          )
        )
        throw cleanupError
      }
    }
  }
  let recorded = JSON.parse(await readFile(join(run, 'results.json'), 'utf8'))
  if (recorded.status === 'running') {
    // The runner ended before recording an outcome.
    recorded = { status: 'failed', error: 'The native runner ended without recording a result' }
    await writeFile(join(run, 'results.json'), JSON.stringify(recorded, null, 2))
  }
  // Test-adapter suites run on the test-support fake provider, so list them apart from real-adapter evidence.
  const suites = recorded.suites ?? recorded.completed ?? []
  for (const [evidence, heading] of [
    ['real-adapter', 'Real-adapter suites'],
    ['test-adapter', 'Test-adapter evidence (test-support fake provider, not a product adapter)']
  ]) {
    const listed = suites.filter((entry) => (entry.evidence ?? 'real-adapter') === evidence)
    if (listed.length) console.log(`${heading}: ${listed.map((entry) => `${entry.suite} ${entry.status}`).join(', ')}`)
  }
  console.log(
    `Native acceptance ${result.status === 0 ? 'passed' : recorded.status === 'unverified' ? 'UNVERIFIED' : 'FAILED'}: ${run}`
  )
  process.exit(recorded.status === 'failed' && result.status === 0 ? 1 : (result.status ?? 1))
}
const run = process.argv[process.argv.indexOf('--runner') + 1]
const binary = process.argv.includes('--binary')
  ? resolve(process.argv[process.argv.indexOf('--binary') + 1])
  : resolve('target/debug', executableName('bytebite-code-desktop'))
const build = {
  binary,
  sha256: createHash('sha256')
    .update(await readFile(binary))
    .digest('hex'),
  backgroundWindow: process.env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND === '1',
  platform: process.platform,
  arch: process.arch,
  node: process.version,
  caseSelection: process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : 'all',
  configuration:
    'acceptance feature + tauri.acceptance.conf.json; embedded WebDriver, bundled frontend, real IPC; no mocks'
}
await writeFile(join(run, 'build.json'), JSON.stringify(build, null, 2))
await copyFile('apps/desktop/src-tauri/tauri.acceptance.conf.json', join(run, 'tauri.acceptance.conf.json'))
const service = await import('@wdio/tauri-service')
const results = []
try {
  if (selectedCase?.startsWith('matrix-')) {
    if (!process.argv.includes('--live')) throw new Error('Matrix cases require --live')
    const { runMatrix } = await import('../tests/native/live-chat-matrix.mjs')
    const directory = join(run, 'matrix')
    await runMatrix({ service, binary, run: directory, only: selectedCase })
    results.push({ suite: 'live-chat-matrix', status: 'passed', results: 'matrix/' + selectedCase + '/result.json' })
  } else if (installedQuestions) {
    const { runInstalledQuestions } = await import('../tests/native/installed-questions.mjs')
    const directory = join(run, 'installed-questions')
    await runInstalledQuestions({ service, binary, run: directory, only: selectedCase })
    results.push({ suite: 'installed-questions', status: 'passed', results: 'installed-questions/results.json' })
  } else if (process.argv.includes('--installed-titles')) {
    const { runInstalledTitles } = await import('../tests/native/session-titles.mjs')
    const directory = join(run, 'installed-titles')
    await mkdir(directory, { recursive: true })
    await runInstalledTitles({ service, binary, run: directory, only: selectedCase })
    results.push({ suite: 'installed-titles', status: 'passed', results: 'installed-titles/results.json' })
  } else if (process.argv.includes('--holistic')) {
    const { runHolisticAcceptance } = await import('../tests/native/holistic-daily-driver.mjs')
    const directory = join(run, 'holistic')
    await mkdir(directory, { recursive: true })
    await runHolisticAcceptance({ service, binary, run: directory, only: selectedCase })
    results.push({ suite: 'holistic', status: 'passed', results: 'holistic/results.json' })
  } else if (process.argv.includes('--work-modes')) {
    const { runWorkModesAcceptance } = await import('../tests/native/work-modes.mjs')
    const directory = join(run, 'work-modes')
    await mkdir(directory, { recursive: true })
    await runWorkModesAcceptance({
      service,
      binary,
      run: directory,
      only: selectedCase,
      live: process.argv.includes('--live')
    })
    results.push({ suite: 'work-modes', status: 'passed', results: 'work-modes/results.json' })
  } else if (process.argv.includes('--claude')) {
    const { runClaudeAcceptance } = await import('../tests/native/claude-sessions.mjs')
    const directory = join(run, 'claude')
    await mkdir(directory, { recursive: true })
    await runClaudeAcceptance({
      service,
      binary,
      run: directory,
      only: selectedCase,
      live: process.argv.includes('--live')
    })
    results.push({
      suite: process.argv.includes('--live') ? 'live-claude' : 'claude',
      status: 'passed',
      results: 'claude/results.json'
    })
  } else if (process.argv.includes('--antigravity')) {
    const { runAntigravityAcceptance } = await import('../tests/native/antigravity-sessions.mjs')
    const directory = join(run, 'antigravity')
    await mkdir(directory, { recursive: true })
    await runAntigravityAcceptance({
      service,
      binary,
      run: directory,
      only: selectedCase,
      live: process.argv.includes('--live')
    })
    results.push({
      suite: process.argv.includes('--live') ? 'live-antigravity' : 'antigravity',
      status: 'passed',
      results: 'antigravity/results.json'
    })
  } else if (process.argv.includes('--paged-history')) {
    const { runPagedHistoryAcceptance } = await import('../tests/native/ui-parity.mjs')
    await runPagedHistoryAcceptance({ service, binary, run: join(run, 'paged-history'), only: selectedCase })
    results.push({ suite: 'paged-history', status: 'passed', results: 'paged-history/results.json' })
  } else if (process.argv.includes('--ui-parity')) {
    const { runUiParityCapture } = await import('../tests/native/ui-parity.mjs')
    await runUiParityCapture({ service, binary, run: join(run, 'ui-parity'), only: selectedCase })
    results.push({ suite: 'ui-parity', status: 'passed', results: 'ui-parity/results.json' })
  } else if (process.argv.includes('--ui-focus')) {
    const { runUiFocusAcceptance } = await import('../tests/native/ui-focus.mjs')
    await runUiFocusAcceptance({
      service,
      binary,
      run: join(run, 'ui-focus'),
      only: process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : undefined
    })
    results.push({ suite: 'ui-focus', status: 'passed', results: 'ui-focus/results.json' })
  } else if (process.argv.includes('--projects')) {
    const { runProjectsAcceptance } = await import('../tests/native/projects-and-sessions.mjs')
    await runProjectsAcceptance({ service, binary, run: join(run, 'projects'), only: selectedCase })
    results.push({ suite: 'projects', status: 'passed', results: 'projects/results.json' })
  } else if (process.argv.includes('--continuation')) {
    const { runContinuationAcceptance } = await import('../tests/native/session-continuation.mjs')
    await runContinuationAcceptance({
      service,
      binary,
      run: join(run, 'continuation'),
      only: selectedCase,
      live: process.argv.includes('--live') || selectedCase?.startsWith('LT')
    })
    results.push({ suite: 'continuation', status: 'passed', results: 'continuation/results.json' })
  } else if (process.argv.includes('--foundation')) {
    const { runFoundationAcceptance } = await import('../tests/native/session-foundation.mjs')
    await runFoundationAcceptance({
      service,
      binary,
      run: join(run, 'foundation'),
      only: process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : undefined
    })
    results.push({ suite: 'foundation', status: 'passed', results: 'foundation/results.json' })
  } else if (process.argv.includes('--history')) {
    const { runHistoryAcceptance } = await import('../tests/native/durable-history.mjs')
    const directory = join(run, 'history')
    await runHistoryAcceptance({
      service,
      binary,
      run: directory,
      only: process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : undefined,
      live: process.argv.includes('--live')
    })
    results.push({ suite: 'history', status: 'passed', results: 'history/results.json' })
  } else if (process.argv.includes('--live')) {
    const { runLiveAcceptance } = await import('../tests/native/codex-live.mjs')
    const directory = join(run, 'live')
    await mkdir(directory, { recursive: true })
    await runLiveAcceptance({
      service,
      binary,
      run: directory,
      only: process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : undefined
    })
    results.push({ suite: 'live-codex', status: 'passed', results: 'live/results.json' })
  } else if (/^(A[25]|composer-finishing)$/.test(selectedCase ?? '') && !process.argv.includes('--codex')) {
    const { runAcceptance } = await import('../tests/native/walking-skeleton.mjs')
    const directory = join(run, 'skeleton')
    await mkdir(directory, { recursive: true })
    await runAcceptance({
      service,
      binary,
      run: directory,
      workspaceRoot: await mkdtemp(join(tmpdir(), 'bytebite-code-native-')),
      only: selectedCase
    })
    results.push({ suite: 'skeleton', evidence: 'test-adapter', status: 'passed', results: 'skeleton/results.json' })
  } else {
    // The default run. Every suite runs even after an earlier one fails, so one
    // failure never hides the state of the rest.
    const all = !process.argv.includes('--codex')
    if (all && selectedCase) throw new Error(`No suite selects case ${selectedCase}; name its suite`)
    const suites = []
    // Evidence says which provider a suite drives: 'test-adapter' (the test-support fake
    // provider, not a product adapter) is reported apart from real-adapter suites.
    const suite = (name, body, hidden = false, evidence = 'real-adapter') =>
      suites.push({ name, body, hidden, evidence })
    if (all)
      suite(
        'skeleton',
        async (directory) => {
          const { runAcceptance } = await import('../tests/native/walking-skeleton.mjs')
          await mkdir(directory, { recursive: true })
          await runAcceptance({
            service,
            binary,
            run: directory,
            workspaceRoot: await mkdtemp(join(tmpdir(), 'bytebite-code-native-'))
          })
        },
        false,
        'test-adapter'
      )
    suite('codex', async (directory) => {
      const { runCodexAcceptance } = await import('../tests/native/codex-deterministic.mjs')
      await runCodexAcceptance({ service, binary, run: directory, only: selectedCase })
    })
    if (all) {
      suite('history', async (directory) => {
        const { runHistoryAcceptance } = await import('../tests/native/durable-history.mjs')
        await runHistoryAcceptance({ service, binary, run: directory })
      })
      suite('foundation', async (directory) => {
        const { runFoundationAcceptance } = await import('../tests/native/session-foundation.mjs')
        await runFoundationAcceptance({ service, binary, run: directory })
      })
      suite('paged-history', async (directory) => {
        const { runPagedHistoryAcceptance } = await import('../tests/native/ui-parity.mjs')
        await runPagedHistoryAcceptance({ service, binary, run: directory })
      })
      suite('continuation', async (directory) => {
        const { runContinuationAcceptance } = await import('../tests/native/session-continuation.mjs')
        await runContinuationAcceptance({ service, binary, run: directory })
      })
      suite('projects', async (directory) => {
        const { runProjectsAcceptance } = await import('../tests/native/projects-and-sessions.mjs')
        await runProjectsAcceptance({ service, binary, run: directory })
      })
      suite('controls', async (directory) => {
        const { runControlsAcceptance } = await import('../tests/native/ui-parity.mjs')
        await runControlsAcceptance({ service, binary, run: directory })
      })
      suite('closeout', async (directory) => {
        const { runCloseoutAcceptance } = await import('../tests/native/ui-parity.mjs')
        await runCloseoutAcceptance({ service, binary, run: directory })
      })
      suite('claude', async (directory) => {
        const { runClaudeAcceptance } = await import('../tests/native/claude-sessions.mjs')
        await mkdir(directory, { recursive: true })
        await runClaudeAcceptance({ service, binary, run: directory })
      })
      suite('antigravity', async (directory) => {
        const { runAntigravityAcceptance } = await import('../tests/native/antigravity-sessions.mjs')
        await mkdir(directory, { recursive: true })
        await runAntigravityAcceptance({ service, binary, run: directory })
      })
      // Work modes drive their menus in a hidden window; the other suites need a visible one.
      suite(
        'work-modes',
        async (directory) => {
          const { runWorkModesAcceptance } = await import('../tests/native/work-modes.mjs')
          await mkdir(directory, { recursive: true })
          await runWorkModesAcceptance({ service, binary, run: directory })
        },
        true
      )
    }
    const requested = process.env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND
    for (const { name, body, hidden, evidence } of suites) {
      if (hidden) process.env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND = '1'
      try {
        await body(join(run, name))
        results.push({ suite: name, evidence, status: 'passed', results: `${name}/results.json`, hiddenWindow: hidden })
      } catch (error) {
        console.error(error)
        results.push({
          suite: name,
          evidence,
          status: error.code === 'NATIVE_INPUT_UNVERIFIED' ? 'unverified' : 'failed',
          results: `${name}/results.json`,
          hiddenWindow: hidden,
          error: String(error)
        })
      } finally {
        if (requested === undefined) delete process.env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND
        else process.env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND = requested
      }
    }
  }
  // Unverified means nothing failed, but some cases need a person's physical input.
  const status = results.some((result) => result.status === 'failed')
    ? 'failed'
    : results.some((result) => result.status === 'unverified')
      ? 'unverified'
      : 'passed'
  await writeFile(join(run, 'results.json'), JSON.stringify({ status, suites: results }, null, 2))
  if (status !== 'passed') process.exitCode = status === 'unverified' ? UNVERIFIED_EXIT : 1
} catch (error) {
  console.error(error)
  const unverified = error.code === 'NATIVE_INPUT_UNVERIFIED'
  await writeFile(
    join(run, 'results.json'),
    JSON.stringify(
      {
        status: unverified ? 'unverified' : 'failed',
        completed: results,
        error: String(error),
        ...(process.argv.includes('--ui-focus') ? { cases: 'ui-focus/results.json' } : {}),
        ...(process.argv.includes('--paged-history') ? { cases: 'paged-history/results.json' } : {}),
        ...(unverified && !process.argv.includes('--ui-focus') ? { cases: error.cases ?? 'projects/results.json' } : {})
      },
      null,
      2
    )
  )
  process.exitCode = unverified ? UNVERIFIED_EXIT : 1
}
