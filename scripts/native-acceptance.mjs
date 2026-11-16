import { spawnSync } from 'node:child_process'
import { mkdir, mkdtemp, readFile, writeFile, copyFile, cp, link, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { resolve, join } from 'node:path'
import { createHash } from 'node:crypto'
import { stageProcesses, cleanupStage, preserveFixtures } from './process-staging.mjs'

const selectedCase = process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : undefined
if (/^WML?-(Codex|Claude)$/.test(selectedCase ?? '') && !process.argv.includes('--work-modes'))
  process.argv.push('--work-modes')
if (selectedCase?.startsWith('WML-') && !process.argv.includes('--live')) process.argv.push('--live')
if (/^PH[1-9]$/.test(selectedCase ?? '') && !process.argv.includes('--paged-history'))
  process.argv.push('--paged-history')
if (selectedCase?.startsWith('PJ') && !process.argv.includes('--projects')) process.argv.push('--projects')
if (/^(LT|T)\d/.test(selectedCase ?? '') && !process.argv.includes('--continuation'))
  process.argv.push('--continuation')
if (selectedCase?.startsWith('N') && !process.argv.includes('--foundation')) process.argv.push('--foundation')

if (!process.argv.includes('--runner')) {
  const run = resolve('artifacts/native', new Date().toISOString().replaceAll(':', '-'))
  await mkdir(run, { recursive: true })
  await writeFile(resolve('artifacts/native/latest-run.txt'), `${run}\n`)
  await writeFile(
    join(run, 'results.json'),
    JSON.stringify(
      {
        status: 'unverified',
        suite: process.argv.includes('--work-modes')
          ? 'work-modes'
          : process.argv.includes('--claude')
            ? process.argv.includes('--live')
              ? 'live-claude'
              : 'claude'
            : process.argv.includes('--mock')
              ? 'mock'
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
  if (!process.argv.includes('--built')) {
    console.log('Building native acceptance application')
    const build = spawnSync('pnpm', ['native:build'], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
    await writeFile(join(run, 'build.log'), `${build.stdout ?? ''}${build.stderr ?? ''}${build.error ?? ''}`)
    if (build.status !== 0) {
      console.error(`Native build failed: ${run}/build.log`)
      process.exit(build.status ?? 1)
    }
  }
  const stage = await stageProcesses(
    [
      'sphyrna-desktop',
      'sphyrna-fake-provider',
      'sphyrna-runtime-launcher',
      'sphyrna-scripted-codex',
      'sphyrna-scripted-claude'
    ].map((name) => resolve('target/debug', name))
  )
  const stagedRun = join(stage.root, 'run')
  let result
  let failure
  try {
    await mkdir(stagedRun)
    let host = join(stage.bin, 'sphyrna-desktop')
    let pickerEnv = {}
    if (process.env.SPHYRNA_MANUAL_PICKER === '1') {
      const bundle = join(stage.root, 'Sphyrna Acceptance.app')
      const contents = join(bundle, 'Contents')
      const macos = join(contents, 'MacOS')
      await mkdir(macos, { recursive: true })
      await copyFile('tests/fixtures/native/Info.plist', join(contents, 'Info.plist'))
      for (const binary of stage.binaries) {
        const wrapped = join(macos, binary.staged.split('/').at(-1))
        await link(binary.staged, wrapped)
        const wrappedHash = createHash('sha256')
          .update(await readFile(wrapped))
          .digest('hex')
        if (wrappedHash !== binary.sha256) throw new Error(`Wrapped executable differs: ${binary.source}`)
        binary.wrapped = wrapped
      }
      host = join(macos, 'sphyrna-desktop')
      const request = resolve('artifacts/native/picker-request.json')
      const response = resolve('artifacts/native/picker-response.json')
      await rm(request, { force: true })
      await rm(response, { force: true })
      pickerEnv = { SPHYRNA_PICKER_REQUEST: request, SPHYRNA_PICKER_RESPONSE: response, SPHYRNA_PICKER_BUNDLE: bundle }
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
      `Running ${process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : process.argv.includes('--work-modes') ? (process.argv.includes('--live') ? 'WML-Codex and WML-Claude' : 'WM-Codex and WM-Claude') : process.argv.includes('--claude') ? (process.argv.includes('--live') ? 'CL1–CL6' : 'CS1') : process.argv.includes('--paged-history') ? 'PH1–PH9 native cases' : process.argv.includes('--projects') ? 'PJ1–PJ6 and migration' : process.argv.includes('--continuation') ? (process.argv.includes('--live') ? 'LT1–LT2' : 'T1–T8') : process.argv.includes('--mock') ? 'Mock journey walkthroughs' : process.argv.includes('--ui-parity') ? 'UI parity captures' : process.argv.includes('--ui-focus') ? 'F1–F6' : process.argv.includes('--foundation') ? 'N1–N5' : process.argv.includes('--history') ? (process.argv.includes('--live') ? 'H6' : 'H1–H5') : process.argv.includes('--live') ? 'L1–L4' : process.argv.includes('--codex') ? 'C1–C6' : 'A1–A6, C1–C6, H1–H5, N1–N5, T1–T8 and PJ1–PJ6'} in native WebKit`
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
        ...(process.argv.includes('--work-modes') ? ['--work-modes'] : []),
        ...(process.argv.includes('--claude') ? ['--claude'] : []),
        ...(process.argv.includes('--history') ? ['--history'] : []),
        ...(process.argv.includes('--foundation') ? ['--foundation'] : []),
        ...(process.argv.includes('--continuation') ? ['--continuation'] : []),
        ...(process.argv.includes('--projects') ? ['--projects'] : []),
        ...(process.argv.includes('--ui-focus') ? ['--ui-focus'] : []),
        ...(process.argv.includes('--ui-parity') ? ['--ui-parity'] : []),
        ...(process.argv.includes('--paged-history') ? ['--paged-history'] : []),
        ...(process.argv.includes('--mock') ? ['--mock'] : []),
        ...(process.argv.includes('--case') ? ['--case', process.argv[process.argv.indexOf('--case') + 1]] : [])
      ],
      {
        encoding: 'utf8',
        maxBuffer: 64 * 1024 * 1024,
        env: { ...process.env, ...pickerEnv, TMPDIR: `${stage.temporary}/` }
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
      if (!failure && result?.status === 0) throw cleanupError
    }
  }
  const recorded = JSON.parse(await readFile(join(run, 'results.json'), 'utf8'))
  console.log(
    `Native acceptance ${result.status === 0 ? 'passed' : recorded.status === 'unverified' ? 'UNVERIFIED' : 'FAILED'}: ${run}`
  )
  process.exit(result.status ?? 1)
}
const run = process.argv[process.argv.indexOf('--runner') + 1]
const binary = process.argv.includes('--binary')
  ? resolve(process.argv[process.argv.indexOf('--binary') + 1])
  : resolve('target/debug/sphyrna-desktop')
const build = {
  binary,
  sha256: createHash('sha256')
    .update(await readFile(binary))
    .digest('hex'),
  backgroundWindow: process.env.SPHYRNA_ACCEPTANCE_BACKGROUND === '1',
  platform: process.platform,
  arch: process.arch,
  node: process.version,
  caseSelection: process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : 'all',
  configuration: process.argv.includes('--mock')
    ? 'acceptance mock host + isolated store; native WebKit mock.html; simulated source, no startup checks, page IPC or provider work'
    : 'acceptance feature + tauri.acceptance.conf.json; embedded WebDriver, bundled frontend, real IPC; no mocks'
}
await writeFile(join(run, 'build.json'), JSON.stringify(build, null, 2))
await copyFile('apps/desktop/src-tauri/tauri.acceptance.conf.json', join(run, 'tauri.acceptance.conf.json'))
const service = await import('@wdio/tauri-service')
const results = []
try {
  if (process.argv.includes('--work-modes')) {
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
  } else if (process.argv.includes('--mock')) {
    const { runMockJourneys } = await import('../tests/native/mock-journeys.mjs')
    await runMockJourneys({ service, binary, run: join(run, 'mock'), only: selectedCase })
    results.push({ suite: 'mock', status: 'passed', results: 'mock/results.json' })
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
  } else {
    if (!process.argv.includes('--codex')) {
      const { runAcceptance } = await import('../tests/native/walking-skeleton.mjs')
      const directory = join(run, 'skeleton')
      await mkdir(directory, { recursive: true })
      await runAcceptance({
        service,
        binary,
        run: directory,
        workspaceRoot: await mkdtemp(join(tmpdir(), 'sphyrna-native-'))
      })
      results.push({ suite: 'skeleton', status: 'passed', results: 'skeleton/results.json' })
    }
    const { runCodexAcceptance } = await import('../tests/native/codex-deterministic.mjs')
    const directory = join(run, 'codex')
    await runCodexAcceptance({
      service,
      binary,
      run: directory,
      only: process.argv.includes('--case') ? process.argv[process.argv.indexOf('--case') + 1] : undefined
    })
    results.push({ suite: 'codex', status: 'passed', results: 'codex/results.json' })
    if (!process.argv.includes('--codex')) {
      const { runHistoryAcceptance } = await import('../tests/native/durable-history.mjs')
      await runHistoryAcceptance({ service, binary, run: join(run, 'history') })
      results.push({ suite: 'history', status: 'passed', results: 'history/results.json' })
      const { runFoundationAcceptance } = await import('../tests/native/session-foundation.mjs')
      await runFoundationAcceptance({ service, binary, run: join(run, 'foundation') })
      results.push({ suite: 'foundation', status: 'passed', results: 'foundation/results.json' })
      const { runPagedHistoryAcceptance } = await import('../tests/native/ui-parity.mjs')
      await runPagedHistoryAcceptance({ service, binary, run: join(run, 'paged-history') })
      results.push({ suite: 'paged-history', status: 'passed', results: 'paged-history/results.json' })
      const { runContinuationAcceptance } = await import('../tests/native/session-continuation.mjs')
      await runContinuationAcceptance({ service, binary, run: join(run, 'continuation') })
      results.push({ suite: 'continuation', status: 'passed', results: 'continuation/results.json' })
      const { runProjectsAcceptance } = await import('../tests/native/projects-and-sessions.mjs')
      await runProjectsAcceptance({ service, binary, run: join(run, 'projects') })
      results.push({ suite: 'projects', status: 'passed', results: 'projects/results.json' })
    }
  }
  await writeFile(join(run, 'results.json'), JSON.stringify({ status: 'passed', suites: results }, null, 2))
} catch (error) {
  console.error(error)
  await writeFile(
    join(run, 'results.json'),
    JSON.stringify(
      {
        status: error.code === 'NATIVE_INPUT_UNVERIFIED' ? 'unverified' : 'failed',
        completed: results,
        error: String(error),
        ...(process.argv.includes('--ui-focus') ? { cases: 'ui-focus/results.json' } : {}),
        ...(process.argv.includes('--paged-history') ? { cases: 'paged-history/results.json' } : {}),
        ...(error.code === 'NATIVE_INPUT_UNVERIFIED' && !process.argv.includes('--ui-focus')
          ? { cases: 'projects/results.json' }
          : {})
      },
      null,
      2
    )
  )
  process.exitCode = 1
}
