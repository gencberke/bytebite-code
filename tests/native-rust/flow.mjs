// Run an explicit GPUI acceptance build with a fresh profile and the scripted
// peer. Capture the app's own content. Never read other windows or profiles.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { constants, createReadStream } from 'node:fs'
import {
  copyFile,
  lstat,
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  realpath,
  rename,
  rm,
  rmdir,
  writeFile
} from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { parseArgs } from 'node:util'
import { journeys, checkDelivery } from './journeys.mjs'
import { submissions, checkSubmissions } from './submissions.mjs'
import { initializeWorkspace, privateEnvironment } from './scratch.mjs'

const { values } = parseArgs({
  options: {
    bin: { type: 'string' },
    'check-build': { type: 'boolean' },
    steps: { type: 'string' },
    case: { type: 'string' },
    occluded: { type: 'boolean', default: false },
    background: { type: 'boolean', default: false },
    secondary: { type: 'string' },
    'first-run': { type: 'boolean', default: false },
    reply: { type: 'string' }
  }
})
const windows = process.platform === 'win32'
if (values.secondary !== undefined) {
  assert.ok(
    windows && !values.occluded && ['passive', 'focused'].includes(values.secondary),
    'use --secondary passive or --secondary focused with a visible Windows driver'
  )
}
if (values.background) assert.equal(process.platform, 'darwin', 'background runs need macOS')
assert.ok(
  windows || process.platform === 'darwin' || values['check-build'],
  'use linux-flow.sh for a private X11 display'
)
assert.ok(values.bin, 'pass the directory containing a driver build and scripted peer')
assert.ok(!values.case || (!values.steps && !values.reply && !values['first-run']), 'use --case on its own')
const name = values.case ?? (values.steps || values.reply || values['first-run'] ? 'custom' : 'main')
assert.ok(!name.startsWith('mac-') || process.platform === 'darwin', name + ' needs AppKit')
const submission = Object.hasOwn(submissions, name)
assert.ok(!values.case || values.case === 'main' || submission || Object.hasOwn(journeys, name), 'unknown journey')
const journey = submission ? submissions[name] : Object.hasOwn(journeys, name) ? journeys[name] : {}
const generatedFiles = name === 'generated-files'
const replyImages = name === 'reply-gallery' || name === 'reply-image-tail'
const video = name === 'panel-video'
const retryPage = name === 'live-card-retry'
if (retryPage) assert.ok(!values.occluded, 'live-card-retry requires a visible window')
if (video) assert.ok(windows && !values.occluded, 'panel-video requires a visible Windows WebView2 host')
const remote = name === 'remote'
const activeList = ['activity-idle', 'activity-archive', 'activity-worktree', 'archive-undo'].includes(name)
const offlineGrant = name === 'remote-offline-grant' || name === 'remote-offline-write-error'
const multi = name === 'question-multi'
const delegateWait = name === 'delegate-wait'
const delegateParked = name === 'delegate-parked'
const delegateApprovals = name === 'delegate-approvals'
// These open a viewer, copy text or depend on the focused caret. A hidden or
// inactive window fails them late, so refuse one before the launch.
const needsFocus =
  generatedFiles ||
  name === 'saved-images' ||
  replyImages ||
  journey.taskDetails ||
  journey.redrawBudget ||
  [
    'attachments',
    'background-stream',
    'composing-first-receipt',
    'idle-composer',
    'session-preview',
    'side-recovery',
    'sidebar-peek',
    'stream-reply'
  ].includes(name)
if (needsFocus) {
  assert.ok(!values.background && !values.occluded, name + ' requires a focused window')
  assert.ok(values.secondary !== 'passive', name + ' requires a focused window, use --secondary focused')
}
if (
  values.background &&
  (offlineGrant ||
    name === 'remote-pairing-focus' ||
    journey.html ||
    activeList ||
    multi ||
    ['question-pair', 'question-receipt', 'question-many', 'mac-quit', 'mac-focus-login'].includes(name))
) {
  throw new Error('This journey requires a visible window')
}
if (activeList) assert.ok(!values.occluded, 'Activity needs a visible window')
const reply = journey.reply ?? values.reply
const questionPair = name === 'question-pair' || name === 'question-receipt'
const largeOutput = name === 'large-output' || name === 'archive-session'
const streamReply = name === 'stream-reply' || name === 'delta-reply' || name === 'tail-reply'

function peerScenario() {
  if (submission && journey.scenario) return journey.scenario
  if (multi) return 'question'
  if (journey.approval) return 'approval-command'
  if (delegateParked) return 'delegate-wait'
  if (delegateWait || delegateApprovals) return name
  if (journey.taskDetails) return 'multiplexed-background'
  if (name === 'mac-focus-login') return 'setup'
  if (remote) return 'ordinary'
  if (journey.retry) return 'usage-limit-superseded'
  if (reply) return 'measure-reply'
  if (journey.stream) return 'measure-stream'
  if (name === 'question-many') return name
  if (questionPair) return 'question-pair'
  if (largeOutput) return 'large-output'
  if (streamReply) return 'stream-reply'
  if (name === 'long-reply') return 'large-content'
  if (name === 'large-diff') return name
  return 'streamed'
}

const binary = (part) => 'bytebite-code-' + part + (windows ? '.exe' : '')

// Read only in preflight. For a real run verify the private copies that
// will execute. A marker catches an accidental mix-up, not a hostile build.
async function driverFiles(destination) {
  const hashes = {}
  let protocol = null
  let secondary = false
  const parts = ['native', 'scripted-codex']
  if (multi) parts.push('scripted-claude')
  if (!windows) parts.push('launcher')
  for (const part of parts) {
    let scripted = false
    const name = binary(part)
    const source = resolve(values.bin, name)
    assert.ok((await lstat(source)).isFile(), 'expected a regular build output: ' + name)
    const output = destination ? join(destination, name) : source
    if (destination) await copyFile(source, output, constants.COPYFILE_FICLONE)
    const digest = createHash('sha256')
    let suffix = Buffer.alloc(0)
    for await (const bytes of createReadStream(output)) {
      digest.update(bytes)
      if (part === 'launcher' || (part === 'native' ? protocol && (!values.secondary || secondary) : scripted)) continue
      const data = Buffer.concat([suffix, bytes])
      if (part === 'native') {
        if (data.includes('BYTEBITE_CODE_NATIVE_SECONDARY')) secondary = true
        for (const kind of ['DEBUG', 'RELEASE']) {
          const marker = 'BYTEBITE_CODE_NATIVE_' + kind + '_DRIVER_V1'
          if (data.includes(marker)) protocol = marker
        }
      } else {
        scripted = data.includes(
          part === 'scripted-claude' ? 'BYTEBITE_CODE_CLAUDE_SCENARIO' : 'BYTEBITE_CODE_CODEX_SCENARIO'
        )
      }
      suffix = data.subarray(-64)
    }
    if (part.startsWith('scripted-')) assert.ok(scripted, 'expected the ' + part + ' peer')
    hashes[name] = digest.digest('hex')
  }
  assert.ok(protocol, 'refusing to launch an ordinary desktop build')
  if (values.secondary) assert.ok(secondary, 'driver lacks secondary display support')
  return { protocol, hashes }
}

if (values['check-build']) {
  const files = await driverFiles()
  console.log(JSON.stringify({ platform: process.platform, arch: process.arch, ...files }))
  process.exit(0)
}

if (
  name === 'sibling-host' ||
  name === 'sibling-reader' ||
  name === 'archive-host' ||
  name === 'archive-reader' ||
  name.startsWith('retain-host-') ||
  name === 'retain-reader'
) {
  assert.ok(
    ['archive-reader', 'retain-reader', 'sibling-reader'].includes(name),
    'launch desktop pairing via the reader'
  )
  assert.ok(!values.secondary, 'desktop pairing does not support secondary display selection')
  assert.ok(!values.background && !values.occluded, 'desktop pairing needs visible windows')
  const { desktopPair } = await import('./desktop-pair.mjs')
  await desktopPair({
    driverFiles,
    binary,
    gateway: resolve(values.bin, binary('directory')),
    readerCase: name
  })
  process.exit(0)
}

const program =
  journey.steps ?? JSON.parse(await readFile(resolve(values.steps ?? 'apps/native/src/acceptance/steps.json'), 'utf8'))
const temp = windows ? join(process.env.LOCALAPPDATA, 'Temp') : '/private/tmp'
// WebView2 may keep its profile locked beyond controller close. Give the
// driver its own temporary parent so the check can never see another run.
const scratch = await mkdtemp(join(temp, 'bb-'))
const root = await realpath(await mkdtemp(join(scratch, 'byte-rust-')))
const path = (name) => join(root, name)
console.log(root)
const directory = path('bin')
for (const sub of ['bin', 'trace', 'control', 'template', 'home']) await mkdir(path(sub), { mode: 0o700 })
const host = join(directory, binary('native'))
const peer = join(directory, binary('scripted-codex'))
const { protocol, hashes } = await driverFiles(directory)
const workspace = path('workspace')
const steps = path('steps.json')
const control = path('control')
const trace = path('trace')
const home = path('home')
const env = await privateEnvironment(home, scratch, { remote })
if (values.secondary) env.BYTEBITE_CODE_NATIVE_SECONDARY = values.secondary
Object.assign(env, {
  BYTEBITE_CODE_DATA_DIR: path('store'),
  BYTEBITE_CODE_WORKSPACE: workspace,
  BYTEBITE_CODE_CODEX_EXECUTABLE: peer,
  BYTEBITE_CODE_CODEX_CONTROL_DIR: control,
  BYTEBITE_CODE_CODEX_TRACE_DIR: trace,
  ...(multi
    ? { BYTEBITE_CODE_CLAUDE_CONTROL_DIR: control, BYTEBITE_CODE_CLAUDE_SCENARIO: peerScenario() }
    : { BYTEBITE_CODE_CODEX_SCENARIO: peerScenario() }),
  CODEX_HOME: path('store/codex-home'),
  RUST_BACKTRACE: '1'
})
if (generatedFiles) env.BYTEBITE_CODE_NATIVE_MEASURE_PANES = '1'
if (name === 'queue-reading') env.BYTEBITE_CODE_NATIVE_MEASURE_HISTORY = '1'
if (name === 'workspace-notice') {
  assert.ok(!values.occluded && !values.background, 'Capture a visible workspace tooltip')
  delete env.BYTEBITE_CODE_WORKSPACE
  await writeFile(join(control, 'managed-workspace'), '', { flag: 'wx' })
}
if (values.occluded || values.background) env.BYTEBITE_CODE_NATIVE_OCCLUDED = '1'
if (values.background) env.BYTEBITE_CODE_NATIVE_BACKGROUND = '1'
if (values['first-run'] || journey.firstRun) env.BYTEBITE_CODE_NATIVE_FIRST_RUN = '1'
const sideLock = name === 'side-stop-locked'
const blockRead = sideLock || name === 'stop-before-receipt-locked'
// The app writes ahead, where an exclusive writer cannot block a read.
if (blockRead) env.BYTEBITE_CODE_TEST_READ_LOCK = '1'
const project = remote
  ? join(workspace, 'remote-workbench')
  : name === 'activity-worktree'
    ? path('repository')
    : workspace
const git = await initializeWorkspace(root, project, env, async (run) => {
  if (name === 'changes-refresh' || name === 'panel-deleted' || name === 'panel-editor') {
    await writeFile(join(project, 'review.txt'), 'initial\n', { flag: 'wx' })
    run('-C', project, 'add', 'review.txt')
  }
  if (!remote) return
  if (!windows) env.SHELL = '/bin/sh'
  await writeFile(join(project, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n', { flag: 'wx' })
  run('-C', project, 'add', 'fixture.txt')
  await writeFile(join(control, 'continue'), '', { flag: 'wx' })
})
if (name === 'panel-deleted') await rm(join(workspace, 'review.txt'))
if (name === 'changes-refresh') await writeFile(join(workspace, 'review.txt'), 'before\n')
if (name === 'activity-worktree') git('-C', project, 'worktree', 'add', '-q', '-b', 'activity-check', workspace)
if (replyImages) {
  for (const file of ['chart.png', 'map.png']) {
    await copyFile(resolve('apps/desktop/src-tauri/icons/icon.png'), join(workspace, file), constants.COPYFILE_EXCL)
  }
}
const previews = video ? ['Clip.mp4'] : name === 'panel-documents' ? ['Report.pdf', 'Slides.pptx'] : []
for (const file of previews) {
  await copyFile(resolve('tests/native/fixtures/file-previews', file), join(workspace, file), constants.COPYFILE_EXCL)
}
if (name === 'panel-workspace-keys' || name === 'recall-text') {
  const files =
    name === 'recall-text' ? ['note-a.txt', 'note-b.txt'] : ['alpha.txt', 'baker.txt', 'bravo.txt', 'romeo.txt']
  for (const file of files) {
    await writeFile(join(workspace, file), file + '\n', { flag: 'wx' })
  }
}
if (name === 'draft-branch') {
  const head = git('-C', workspace, 'rev-parse', 'HEAD').toString().trim()
  const input = Array.from(
    { length: 32 },
    (_, i) => `create refs/heads/topic${String(i).padStart(2, '0')} ${head}\n`
  ).join('')
  execFileSync('git', ['-C', workspace, 'update-ref', '--stdin'], { input, env, cwd: root, windowsHide: true })
}
if (name === 'activity-idle') await writeFile(join(control, 'idle-filter'), '')
if (offlineGrant) await writeFile(join(control, 'offline-grant'), '', { flag: 'wx' })
if (journey.twoAccounts) await writeFile(join(control, 'primary-signed-out'), '')
if (name === 'mac-focus-login') await writeFile(join(control, 'protocol-ready'), '')
if (journey.secondModel) await writeFile(join(control, 'extended-model-catalog'), '')
if (journey.holdSecond) await writeFile(join(control, 'hold-second'), '')
if (name === 'tail-reply') await writeFile(join(control, 'partial-tail'), '')
if (name === 'delta-reply') await writeFile(join(control, 'stream-deltas'), '')
const coveredStream = name === 'covered-stream' || name === 'background-stream'
if (coveredStream) await writeFile(join(control, 'measure-hold'), '')
if (journey.stream) await writeFile(join(control, 'measure-stream.json'), JSON.stringify(journey.stream))
const writeReport = () => writeFile(join(workspace, 'report.html'), journey.html, { flag: 'wx' })
if (journey.html && !retryPage) await writeReport()
if (needsFocus && program[0].op === 'wait') Object.assign(program[0].state, { visible: true, active_window: true })
await writeFile(steps, JSON.stringify(program))
await writeFile(
  path('run.json'),
  JSON.stringify(
    {
      protocol,
      hashes,
      options: values,
      platform: process.platform,
      arch: process.arch,
      stepsSha256: createHash('sha256').update(JSON.stringify(program)).digest('hex'),
      scenario: peerScenario(),
      stream: journey.stream,
      frames: journey.frames
    },
    null,
    2
  )
)
for (const flag of ['more', 'interrupt-terminal']) await writeFile(join(control, flag), '')
if (journey.approval?.command) await writeFile(join(control, 'review-command'), journey.approval.command)
if (questionPair) await writeFile(join(control, name === 'question-receipt' ? 'long-receipt' : 'long-question'), '')
if (largeOutput) await writeFile(join(workspace, 'large-command-source.txt'), journey.source)
if (name === 'large-diff' || name === 'submission-restart') await writeFile(join(control, 'continue'), '')
if (name === 'long-reply') {
  await writeFile(join(workspace, 'large-reply-source.md'), journey.source())
  await writeFile(join(workspace, 'large-command-source.txt'), 'Completed')
  await writeFile(join(workspace, 'report.html'), '<!doctype html><title>Local report</title>')
  await writeFile(join(control, 'continue'), '')
}
if (journey.unavailableMainHistory || journey.restoreTranscript)
  await writeFile(join(control, 'unavailable-main-history'), '')
if (journey.unavailableSideHistory) await writeFile(join(control, 'unavailable-side-history'), '')
if (reply) {
  await writeFile(join(control, 'measure-stream.json'), JSON.stringify({ reply, fragments: 1, perTick: 1 }))
  if (!generatedFiles && name !== 'details-changes') await writeFile(join(control, 'continue'), '')
}
const focusFolder = path('focus')
const takesFocus = needsFocus && process.platform === 'darwin'
const focus = takesFocus && (await import('../native/measurement-window-phases.mjs'))
if (takesFocus) {
  await mkdir(focusFolder, { mode: 0o700 })
  await focus.buildFocusApp(focusFolder)
}
const child = spawn(host, ['--acceptance-steps', steps], {
  cwd: root,
  env,
  stdio: remote ? 'pipe' : ['ignore', 'ignore', 'pipe']
})
const exit = once(child, 'close')
let stderr = ''
child.stderr.setEncoding('utf8').on('data', (chunk) => {
  stderr = (stderr + chunk).slice(-16384)
})
let focusedAt
const soft = setTimeout(() => child.kill('SIGTERM'), 245000)
const hard = setTimeout(() => child.kill('SIGKILL'), 250000)
const parseLines = (bytes) => bytes.toString('utf8').trim().split(/\r?\n/).filter(Boolean).map(JSON.parse)
const lines = async (file) => parseLines(await readFile(path(file)))
const deadline = Date.now() + 245000
// Join the rendered origin and the real endpoint receipt to the native thread by its unique brief.
// The two peers may use the same numeric request ID in different processes.
function checkChildApprovals(trace, events, journal) {
  const outgoing = trace.filter((e) => e.direction === 'out').map((e) => e.message)
  const incoming = trace.filter((e) => e.direction === 'in').map((e) => e.message)
  const starts = outgoing.filter((m) => m.method === 'turn/start').map((m) => m.params)
  assert.equal(starts.length, 3)
  const parent = starts[0].threadId
  assert.ok(!outgoing.some((m) => m.method === 'turn/interrupt'))
  assert.deepEqual(
    incoming.filter((m) => m.method === 'turn/completed').map((m) => [m.params.threadId, m.params.turn.status]),
    [[parent, 'completed']]
  )
  const calls = journal.filter((e) => e.stage === 'delegate-call')
  assert.equal(calls.length, 2)
  const children = calls.map(({ value }, index) => {
    assert.equal(value.thread, parent)
    assert.equal(value.reply.status, 200)
    const task = value.reply.body.result.structuredContent
    assert.ok(task.session_id && task.turn_id && task.task_id && task.replayed === false)
    const letter = index ? 'B' : 'A'
    const thread = starts.find((p) => p.input[0].text === 'Hold archive child ' + letter).threadId
    return { task, thread, origin: 'Check ' + letter, command: 'check-' + letter.toLowerCase() }
  })
  assert.notEqual(children[0].task.session_id, children[1].task.session_id)
  assert.notEqual(children[0].task.task_id, children[1].task.task_id)
  const frames = events.filter((e) => e.capture).map((e) => e.state)
  assert.deepEqual(
    frames.map((s) => s.child_approvals.length),
    [2, 1, 0]
  )
  const [both, remaining] = frames
  assert.ok(both.session_id && both.turn_id)
  for (const frame of frames) {
    assert.equal(frame.session_id, both.session_id)
    assert.equal(frame.turn_id, both.turn_id)
    assert.deepEqual(frame.delegate_ids.toSorted(), children.map(({ task }) => [task.session_id, task.task_id]).sort())
  }
  assert.deepEqual(remaining.child_approvals, [both.child_approvals[0]])
  const requests = incoming.filter((m) => m.method === 'item/commandExecution/requestApproval')
  assert.equal(requests.length, 2)
  const routed = both.child_approvals.toReversed().map((card, index) => {
    const child = children.find(({ task }) => task.session_id === card.session)
    assert.ok(child && card.request && card.session !== both.session_id)
    assert.equal(card.origin, child.origin)
    assert.equal(card.turn, child.task.turn_id)
    assert.equal(card.command, child.command)
    const request = requests.find((m) => m.params.threadId === child.thread)
    assert.ok(request && request.params.command === card.command && request.params.turnId)
    return { thread: child.thread, wire: request.id, result: { decision: index ? 'decline' : 'accept' } }
  })
  assert.notEqual(routed[0].thread, routed[1].thread)
  assert.deepEqual(
    journal.filter((e) => e.stage === 'child-answer').map((e) => e.value),
    routed
  )
  const exchange = []
  for (const { direction, message: m } of trace) {
    if (direction === 'in' && m.method === 'item/commandExecution/requestApproval') exchange.push('ask')
    if (direction === 'out' && (Object.hasOwn(m, 'result') || Object.hasOwn(m, 'error')))
      exchange.push(['answer', m.id, m.result])
    if (direction === 'in' && m.method === 'serverRequest/resolved')
      exchange.push(['resolved', m.params.threadId, m.params.requestId])
  }
  assert.deepEqual(exchange, [
    'ask',
    'ask',
    ...routed.flatMap(({ thread, wire, result }) => [
      ['answer', wire, result],
      ['resolved', thread, wire]
    ])
  ])
}

// macOS may refuse activation to the child of a background terminal. The
// program's first step waits for the active window, so this precedes all input.
async function activated() {
  const front = () => {
    const app = execFileSync('/usr/bin/lsappinfo', ['front'], { encoding: 'utf8' }).trim()
    const info = execFileSync('/usr/bin/lsappinfo', ['info', '-only', 'pid', app], { encoding: 'utf8' })
    return Number(/\bpid"?\s*=\s*(\d+)/.exec(info)?.[1]) === child.pid
  }
  for (let i = 0; i < 12 && child.exitCode === null; i++) {
    if (front()) return Date.now()
    await delay(250)
  }
  if (child.exitCode === null) await focus.yieldMeasurementFocus(focusFolder, child.pid, host)
  return Date.now()
}

// Real input during the run reaches the tested window or takes its focus.
function inputSinceFocus() {
  const registry = execFileSync('/usr/sbin/ioreg', ['-c', 'IOHIDSystem', '-d', '4', '-r'], { encoding: 'utf8' })
  const idleNs = Number(/"HIDIdleTime" = (\d+)/.exec(registry)?.[1])
  return Date.now() - idleNs / 1e6 > focusedAt
}

async function observed(file, marker, count = 1) {
  while (child.exitCode === null && child.signalCode === null && Date.now() < deadline) {
    const log = await readFile(file, 'utf8').catch((err) => {
      if (err.code !== 'ENOENT') throw err
      return ''
    })
    if (log.split(marker, count + 1).length > count) return true
    await delay(50)
  }
  return false
}
try {
  if (takesFocus) focusedAt = await activated()
  if (remote) {
    const { connected } = await import('./remote.mjs')
    await connected(child, resolve(values.bin, binary('directory')), env, path('evidence')).catch(async (error) => {
      child.stdin.end()
      const kill = setTimeout(() => child.kill(), 5000)
      await exit
      clearTimeout(kill)
      await writeFile(path('stderr.log'), stderr)
      throw error
    })
  }
  const eventsFile = path('evidence/events.jsonl')
  if (name === 'inspector-tasks-retry' && (await observed(eventsFile, '"name":"before-stop"'))) {
    const thread = (await lines('trace/codex.jsonl')).find(
      (e) => e.direction === 'out' && e.message.method === 'turn/start'
    ).message.params.threadId
    assert.match(thread, /^shared-[0-9]+-[0-9]+$/)
    const hold = join(control, 'hold-stop-' + thread)
    await writeFile(hold, '', { flag: 'wx' })
    await writeFile(join(control, 'hold-ready'), '', { flag: 'wx' })
    assert.ok(await observed(eventsFile, '"name":"stop-unconfirmed"'))
    const sent = (await lines('trace/codex.jsonl')).filter(
      (e) => e.direction === 'out' && e.message.method === 'thread/backgroundTerminals/terminate'
    )
    assert.equal(sent.length, 1, 'Stop retried without user input')
    await rm(hold)
    await writeFile(join(control, 'retry-stop'), '', { flag: 'wx' })
  }
  if (
    coveredStream &&
    (await observed(eventsFile, name === 'background-stream' ? '"name":"release-stream"' : '"name":"cover-start"'))
  ) {
    await rm(join(control, 'measure-hold'))
    if (
      name === 'background-stream' &&
      (await observed(join(control, 'peer.jsonl'), '"stage":"measure-stream-emitted"'))
    ) {
      await writeFile(join(control, 'reply-emitted'), '', { flag: 'wx' })
    }
    if (await observed(eventsFile, '"name":"finish-stream"')) {
      await writeFile(join(control, 'continue'), '', { flag: 'wx' })
    }
  }
  if (['covered-queue', 'covered-queue-save'].includes(name) && (await observed(eventsFile, '"name":"run-queued"'))) {
    await writeFile(join(control, 'continue'), '', { flag: 'wx' })
  }
  if (name === 'saved-images' && (await observed(eventsFile, '"name":"hold-chart"'))) {
    // Only the exact driver-generated PNG under this run's private store may be held.
    const marker = (await lines('evidence/events.jsonl')).find((e) => e.name === 'hold-chart')
    const { saved_image_id: id, saved_image_bgr: bgr } = marker.state
    assert.match(id, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/)
    assert.deepEqual(bgr, [227, 172, 78])
    const file = path('store/attachments/' + id + '-Chart.png')
    assert.equal(await realpath(file), file)
    const stat = await lstat(file)
    assert.ok(stat.isFile() && stat.nlink === 1 && stat.size > 0 && stat.size < 256 * 1024)
    const bytes = await readFile(file)
    assert.equal(bytes.subarray(0, 8).toString('hex'), '89504e470d0a1a0a')
    const holding = await mkdtemp(join(control, 'held-chart-'))
    const backup = join(holding, 'Chart.png')
    await rename(file, backup)
    try {
      await writeFile(join(control, 'chart-held'), '', { flag: 'wx' })
      assert.ok(await observed(eventsFile, '"name":"restore-chart"'), 'missing preview failure')
    } finally {
      await assert.rejects(lstat(file), { code: 'ENOENT' })
      await rename(backup, file)
      assert.ok((await readFile(file)).equals(bytes), 'chart changed during recovery')
      await rmdir(holding)
    }
    await writeFile(join(control, 'chart-restored'), '', { flag: 'wx' })
  }
  if (name === 'details-changes' && (await observed(join(control, 'peer.jsonl'), '"stage":"measure-stream-emitted"'))) {
    await writeFile(join(control, 'reply-visible'), '')
    if (await observed(eventsFile, '"name":"details-open"')) {
      await writeFile(join(workspace, 'note.txt'), 'New note.\n', { flag: 'wx' })
      await writeFile(join(control, 'continue'), '', { flag: 'wx' })
    }
  }
  if (generatedFiles && (await observed(join(control, 'peer.jsonl'), '"stage":"measure-stream-emitted"'))) {
    // Inside the real Turn checkpoint interval, before scripted Turn completion.
    await mkdir(join(workspace, 'a'))
    await mkdir(join(workspace, 'z'))
    for (const file of ['a/report.csv', 'b.csv', 'c.csv', 'd.csv', 'z/report.csv']) {
      await writeFile(join(workspace, file), 'output,value\n' + file + ',42\n', { flag: 'wx' })
    }
    await writeFile(join(control, 'continue'), '', { flag: 'wx' })
  }
  if (name === 'panel-deleted' && (await observed(eventsFile, '"name":"restore-file"'))) {
    await writeFile(join(workspace, 'review.txt'), 'Recreated in the workspace.\n', { flag: 'wx' })
    await writeFile(join(control, 'file-restored'), '', { flag: 'wx' })
  }
  if (name === 'panel-workspace-keys' && (await observed(eventsFile, '"name":"rename-selection"'))) {
    await rename(join(workspace, 'romeo.txt'), join(workspace, 'romero.txt'))
    await writeFile(join(control, 'selection-renamed'), '', { flag: 'wx' })
  }
  if (retryPage && (await observed(eventsFile, '"name":"restore-report"'))) {
    await writeReport()
    await writeFile(join(control, 'report-restored'), '', { flag: 'wx' })
  }
  if (name === 'changes-refresh' && (await observed(eventsFile, '"name":"edit-workspace"'))) {
    // The same path now has both an index patch and a working tree patch.
    git('-C', workspace, 'add', 'review.txt')
    await writeFile(join(workspace, 'review.txt'), 'after\nsecond line\n')
    await writeFile(join(workspace, 'added.txt'), 'new file\n', { flag: 'wx' })
    await writeFile(join(control, 'workspace-edited'), '', { flag: 'wx' })
    if (await observed(eventsFile, '"name":"stage-workspace"')) {
      git('-C', workspace, 'add', 'review.txt')
      await writeFile(join(control, 'workspace-staged'), '', { flag: 'wx' })
    }
  }
  if (delegateApprovals && (await observed(eventsFile, '"name":"ask-children"'))) {
    await writeFile(join(control, 'ask-children'), '', { flag: 'wx' })
  }
  if ((delegateWait || delegateParked) && (await observed(join(control, 'peer.jsonl'), '"stage":"turn-started"', 3))) {
    await writeFile(join(control, 'children-started'), '', { flag: 'wx' })
    if (await observed(eventsFile, '"name":"release-b"')) {
      await writeFile(join(control, 'release-b'), '', { flag: 'wx' })
      if (await observed(join(control, 'peer.jsonl'), '"stage":"turn-started"', 5)) {
        await writeFile(join(control, 'follow-b-started'), '', { flag: 'wx' })
        if (await observed(join(control, 'peer.jsonl'), '"value":"interrupted"', 2)) {
          await writeFile(join(control, 'children-stopped'), '', { flag: 'wx' })
        }
      }
    }
  }
  if (journey.forkProbe && (await observed(eventsFile, '"name":"refuse-fork"'))) {
    // Only after the source completed. Refuse the real thread/fork, then
    // remove the refusal only after the failed Turn and its journal are visible.
    const refusal = join(control, 'start-failure')
    await writeFile(refusal, '', { flag: 'wx' })
    if (name === 'fork-lost-send' && (await observed(eventsFile, '"name":"allow-fork"'))) {
      await rm(refusal)
      await writeFile(join(control, 'fork-ready'), '', { flag: 'wx' })
    }
  }
  if (journey.followupGate && (await observed(eventsFile, '"name":"arm-followup"'))) {
    // CompletedSession has already consumed its terminal. Hold the next
    // native start or its terminal, never the controller or engine.
    const alternate = journey.followupGate === 'end'
    if (alternate) await rm(join(control, 'continue'))
    await writeFile(join(control, 'hold-followup-' + journey.followupGate), '', { flag: 'wx' })
    if (await observed(eventsFile, '"name":"finish-followup"')) {
      await writeFile(join(control, alternate ? 'continue' : 'release-followup'), '', { flag: 'wx' })
    }
  }
  // Hold the second response until both the working turn and draft are visible.
  // Gate the lock on actual peer work, not just a Working summary.
  if (journey.stopBeforeReceipt && (await observed(join(control, 'peer.jsonl'), '"stage":"streamed-more"'))) {
    await writeFile(join(control, 'provider-streaming'), '', { flag: 'wx' })
  }
  if (
    (blockRead || name.startsWith('draft-write-') || name === 'quit-composing') &&
    (await observed(eventsFile, '"name":"begin-lock"'))
  ) {
    // Only the disposable composer is locked. IMMEDIATE permits draft reads.
    // EXCLUSIVE in rollback-journal mode must also block opening another editor.
    const { DatabaseSync } = await import('node:sqlite')
    const file = path('store/composer.sqlite3')
    assert.equal(await realpath(file), file)
    const db = new DatabaseSync(file, { timeout: 1000 })
    try {
      if (blockRead) assert.equal(db.prepare('PRAGMA journal_mode').get().journal_mode, 'delete')
      db.exec(blockRead ? 'BEGIN EXCLUSIVE' : 'BEGIN IMMEDIATE')
      const read = db.prepare('SELECT target, draft, attempts FROM composer ORDER BY scope, target')
      const before = read.all()
      if (sideLock || name === 'draft-write-replaced') {
        assert.ok(before.length > 0)
        for (const row of before) assert.deepEqual(JSON.parse(row.attempts), [])
      } else {
        assert.equal(before.length, 1)
        const attempts = JSON.parse(before[0].attempts)
        if (blockRead) assert.ok(Array.isArray(attempts) && attempts.length === 1, 'expected one pending send')
        else assert.deepEqual(attempts, [])
      }
      await writeFile(join(control, 'locked'), '', { flag: 'wx' })
      if (sideLock && (await observed(join(control, 'peer.jsonl'), '"stage":"streamed-more"', 2))) {
        await writeFile(join(control, 'provider-streaming'), '', { flag: 'wx' })
      }
      if (blockRead) {
        // On driver failure let the normal exit diagnostics show the last observed state.
        const stopped = await observed(eventsFile, '"name":"stopped"')
        assert.ok(stopped || child.exitCode !== null || child.signalCode !== null, 'no Stop while locked')
      } else {
        assert.ok(await observed(eventsFile, '"name":"refused"'), 'missing refusal while locked')
      }
      db.exec('ROLLBACK')
      assert.deepEqual(read.all(), before, 'the locked composer changed')
    } finally {
      db.close()
    }
    await writeFile(join(control, 'writable'), '', { flag: 'wx' })
  }
  if (name === 'remote-offline-write-error') {
    // Deny the atomic replacement of just this private sample. Keep the
    // previous profile intact so a successful retry has to replace it.
    const file = path('store/remote-host.json')
    const backup = path('control/before-change.json')
    for (const change of ['controls', 'access']) {
      if (!(await observed(eventsFile, '"name":"block-' + change + '"'))) break
      assert.equal(await realpath(file), file)
      const before = JSON.parse(await readFile(file, 'utf8'))
      assert.equal(before.enabled, false)
      assert.equal(before.grants.length, 1)
      assert.equal(before.grants[0].sessionControls ?? false, change === 'controls')
      await rename(file, backup)
      await mkdir(file)
      try {
        await writeFile(join(control, change + '-blocked'), '', { flag: 'wx' })
        if (!(await observed(eventsFile, '"name":"restore-' + change + '-file"'))) break
      } finally {
        await rmdir(file)
        await rename(backup, file)
      }
      await writeFile(join(control, change + '-writable'), '', { flag: 'wx' })
    }
  }
  if (name === 'mac-focus-login' && (await observed(join(trace, 'codex.jsonl'), '"signedIn":false', 2))) {
    // The terminal login completes only after the first passive recheck failed.
    await writeFile(join(control, 'auth-ready'), '', { flag: 'wx' })
  }
  if (journey.holdSecond && (await observed(eventsFile, '"name":"release-check"'))) {
    await writeFile(join(control, 'release-check'), '', { flag: 'wx' })
  }
  if (journey.blockFinish && (await observed(eventsFile, '"name":"before-finish"'))) {
    // Only this new, private profile can reach the trigger. Earlier choices still save.
    const { DatabaseSync } = await import('node:sqlite')
    const db = new DatabaseSync(path('store/history.sqlite3'), { timeout: 5000 })
    try {
      db.exec(`CREATE TRIGGER refuse_finish BEFORE INSERT ON settings
         WHEN NEW.key='firstRun.completed' BEGIN SELECT RAISE(ABORT, 'Failed to save setup'); END`)
    } finally {
      db.close()
    }
    await writeFile(join(control, 'finish-blocked'), '', { flag: 'wx' })
  }
  if (journey.retry && (await observed(eventsFile, '"name":"release-retry"'))) {
    await writeFile(join(control, 'continue'), '', { flag: 'wx' })
  }
  if (largeOutput || streamReply) {
    const markers = ['append-output-1', 'append-output-2']
    if (name === 'delta-reply') markers.unshift('delta-prefix-ready')
    if (name !== 'large-output') markers.push('continue')
    for (const marker of markers) {
      if (!(await observed(eventsFile, '"name":"' + marker + '"'))) break
      await writeFile(join(control, marker), '', { flag: 'wx' })
    }
  }
  if (journey.approval || questionPair || name === 'question-many') {
    const journal = join(control, 'peer.jsonl')
    // A received answer, not a UI click or the peer's outgoing question, opens each gate.
    const gates = questionPair ? ['resolution', 'second-resolution'] : ['resolution']
    for (const [index, flag] of gates.entries()) {
      if (!(await observed(journal, '"stage":"answer"', index + 1))) break
      if (index === 0 && !(await observed(eventsFile, '"name":"reviewed-answer"'))) break
      await writeFile(join(control, flag), '', { flag: 'wx' })
      if (!journey.approval && index === gates.length - 1)
        await writeFile(join(control, 'continue'), '', { flag: 'wx' })
    }
  }
  // Release only the read fault. No new engine event should be necessary.
  if (journey.restoreTranscript && (await observed(eventsFile, '"name":"read-failed"'))) {
    await rm(join(control, 'unavailable-main-history'))
    await writeFile(join(control, 'read-available'), '', { flag: 'wx' })
  }
  // Working can precede provider dispatch. Gate Stop on the scripted peer.
  const streams =
    journey.unavailableSideHistory || name === 'side-recovery' ? 2 : journey.unavailableMainHistory ? 1 : 0
  if (streams && (await observed(join(control, 'peer.jsonl'), '"stage":"streamed-more"', streams))) {
    await writeFile(join(control, 'provider-streaming'), '')
  }
  if (name === 'side-recovery' && (await observed(eventsFile, '"name":"arm-side-failure"'))) {
    await writeFile(join(control, 'fail-next-stream'), '', { flag: 'wx' })
    if (await observed(join(control, 'peer.jsonl'), '"stage":"streamed-more"', 3)) {
      await writeFile(join(control, 'side-retried'), '', { flag: 'wx' })
    }
  }
  const [code, signal] = await exit
  await writeFile(path('stderr.log'), stderr)
  if (focusedAt !== undefined && (signal || code) && inputSinceFocus())
    stderr += '\nThe keyboard or pointer was used during this run, which can take its input or focus.'
  assert.equal(signal, null, stderr)
  const crash = name === 'panic-recovery'
  assert.equal(code, crash ? 101 : 0, stderr)
  const events = await lines('evidence/events.jsonl')
  if (crash) {
    assert.equal(events.length, program.length - 1)
    assert.equal(events.at(-1).state.status, 'working')
    const folder = path('store/diagnostics/crashes')
    const records = (await readdir(folder)).filter((file) => /^panic-\d{20}\.txt$/.test(file))
    assert.equal(records.length, 1)
    const report = await readFile(join(folder, records[0]), 'utf8')
    assert.match(report, /^unix_ms=\d+$/m)
    assert.match(report, /^version=\d+\.\d+\.\d+/m)
    assert.match(report, /^revision=[a-f0-9]{40}$/m)
    assert.match(report, /^thread=ThreadId\(\d+\)$/m)
    assert.match(report, /^location=.*acceptance\.rs:\d+:\d+$/m)
    assert.match(report, /backtrace:\s+0:/)
    assert.ok(!report.includes('private driver panic payload'))
  } else {
    const result = events.pop()
    assert.equal(result?.result, 'passed', result?.error ?? stderr)
    assert.equal(events.length, program.length)
  }
  if (values.background)
    assert.ok(
      events.every((e) => !e.state.active_window && !e.state.visible),
      'window was shown'
    )
  assert.ok(events.every((e, i) => e.index === i && e.protocol === protocol && e.op === program[i].op))
  if (name === 'export-session') {
    const [imported, appended, handoff] = ['imported', 'appended', 'handoff'].map(
      (name) => events.find((e) => e.name === name).state
    )
    assert.ok(imported.session_id)
    const start = events.findIndex((e) => e.op === 'extend_sample_history')
    const check = events.findIndex((e) => e.op === 'click_refresh')
    assert.ok(start >= 0 && check > start)
    for (const { state } of events.slice(start, check)) {
      assert.equal(state.session_id, imported.session_id)
      assert.deepEqual(state.sample_ids, imported.sample_ids)
    }
    assert.equal(appended.session_id, imported.session_id)
    assert.equal(handoff.session_id, imported.session_id)
    assert.deepEqual(appended.sample_ids[0], imported.sample_ids[0])
    assert.equal(new Set(appended.sample_ids.flat()).size, 6)
    assert.equal(appended.turn_id, appended.sample_ids[1][0])
    assert.deepEqual(handoff.sample_ids, appended.sample_ids)
    const profile = path('store/codex-home')
    const resume = 'codex resume 4f607aed-bc67-4768-86b7-b598d6ed1cd6'
    const command =
      process.platform === 'darwin'
        ? `(cd -P '${workspace}' && test -d '${profile}' && CODEX_HOME='${profile}' ${resume})`
        : resume
    assert.equal(handoff.sample_command_sha256, createHash('sha256').update(command).digest('hex'))
  }
  if (journey.unavailableMainHistory) {
    const [working, interrupted] = events.filter((e) => e.capture).map((e) => e.state)
    assert.ok(working.turn_id && !working.history && working.status === 'working')
    assert.ok(!interrupted.history && interrupted.status === 'interrupted')
    assert.equal(interrupted.turn_id, working.turn_id, 'Stop changed the active turn')
  }
  if (video) {
    const [, preview, expanded, restored] = events.filter((e) => e.capture).map((e) => e.state)
    assert.ok(preview.preview_id && preview.video_ready)
    assert.equal(expanded.preview_id, preview.preview_id, 'expansion replaced the file preview')
    assert.equal(restored.preview_id, preview.preview_id, 'Escape replaced the file preview')
    const layout = JSON.parse(await readFile(path('store/window-layout.json'), 'utf8'))
    assert.equal(layout.sidebar, false)
    assert.equal(layout.frame.maximized, false)
    // Win32 restore bounds may include chrome outside the client viewport.
    for (const axis of ['width', 'height']) {
      const observed = events.at(-1).state.window_size[axis]
      assert.ok(Math.abs(layout.frame.bounds.size[axis] - observed) < 0.01, 'wrong saved ' + axis)
    }
    assert.notDeepEqual(events.at(-1).state.window_size, preview.window_size, 'resize did not change restore bounds')
  }
  if (retryPage) {
    const frames = events.filter((e) => e.capture).map((e) => e.state)
    assert.equal(frames.length, 9)
    const [missing, covered, returned, ready, narrow, wide, embedded, narrowAgain, released] = frames
    assert.ok(missing.session_id && missing.turn_id && missing.page_starts > 0)
    for (const state of frames) {
      assert.equal(state.session_id, missing.session_id)
      assert.equal(state.turn_id, missing.turn_id)
      assert.equal(state.active, missing.active)
    }
    assert.equal(covered.inspector, true)
    assert.equal(covered.pages.children, 0)
    assert.equal(returned.inspector, false)
    assert.deepEqual(returned.pages, missing.pages)
    assert.equal(returned.page_starts, missing.page_starts, 'report restarted before Retry')
    assert.equal(ready.page_starts, missing.page_starts + 1, 'Retry must start one preview')
    assert.equal(ready.pages.ready, 1)
    // A single admission constructs at most one PageHost. Verify its live
    // child across both resize directions, collapse, and the second expansion.
    for (const state of [narrow, wide, embedded, narrowAgain]) {
      assert.deepEqual(state.pages, { ...ready.pages, expanded: state !== embedded })
      assert.equal(state.page_starts, ready.page_starts, 'a resize or collapse replaced the preview')
    }
    assert.equal(embedded.reply_expand_focused, true)
    assert.equal(released.focus_rendered, true, 'Escape left focus on an unmounted control')
    assert.equal(released.reply_expand_focused, false)
    assert.equal(events.at(-1).state.page_starts, ready.page_starts)
  }
  if (journey.html || video) {
    assert.ok(
      events.every(
        ({ state: { pages: p } }) =>
          p.hosts <= 1 && p.children <= 1 && (p.failed === 0 || (retryPage && p.failed === 1))
      ),
      'overlapping or failed preview'
    )
    if (windows) {
      const profiles = (await readdir(scratch)).filter((entry) => entry.startsWith('bytebite-native-card-'))
      assert.equal(profiles.length, 0, 'WebView2 profiles remained after exit')
    }
  } else {
    assert.ok(
      events.every((e) => e.state.page_starts === 0 && e.state.pages.hosts === 0 && e.state.pages.children === 0),
      'unexpected web content in an ordinary flow'
    )
  }
  if (journey.firstRun || video || journey.reopen) {
    if (journey.blockFinish) {
      const { DatabaseSync } = await import('node:sqlite')
      const db = new DatabaseSync(path('store/history.sqlite3'))
      try {
        db.exec('DROP TRIGGER refuse_finish')
        assert.equal(db.prepare("SELECT value FROM settings WHERE key = 'firstRun.completed'").get(), undefined)
      } finally {
        db.close()
      }
    }
    // Keep first-run enabled. Only the persisted choice can skip it on relaunch.
    const expected = journey.blockFinish
      ? { onboarding: true, setup_step: 'Welcome' }
      : { onboarding: false, editor: true }
    // Reopen the same isolated profile, without any resize step or new
    // provider turn. A previous version marker simulates an in-place upgrade.
    const version = path('store/installed-version')
    const installed = video ? await readFile(version, 'utf8') : null
    if (video) {
      assert.match(installed, /^\d+\.\d+\.\d+/)
      await writeFile(version, '0.0.1\n')
    }
    const reopen = journey.reopen ?? [
      {
        op: 'wait',
        state: video
          ? { online: true, storage_blocked: false, sidebar: false, inspector: false, sessions: 1 }
          : { online: true, storage_blocked: false, setup_dark: true, cursor_editor: true, sessions: 0, ...expected }
      },
      { op: 'capture' }
    ]
    const script = path('reopen.json')
    await writeFile(script, JSON.stringify(reopen), { flag: 'wx' })
    await rename(path('evidence'), path('first-open'))
    try {
      execFileSync(host, ['--acceptance-steps', script], {
        cwd: root,
        env,
        timeout: 45000,
        killSignal: 'SIGKILL'
      })
      const log = await lines('evidence/events.jsonl')
      assert.equal(log.pop()?.result, 'passed')
      assert.equal(log.length, reopen.length)
      if (video) {
        assert.equal(await readFile(version, 'utf8'), installed)
      }
      if (journey.reopen) {
        let expected = events.at(-1).state
        if (['late-first-receipt', 'lost-first-receipt', 'composing-first-receipt'].includes(name)) {
          const original = events.find((e) => e.op === 'wait_first_receipt').state.held_first
          assert.ok(original.command_id && original.session_id && original.turn_id)
          const pending = events.find((e) => e.state.pending_first)?.state
          assert.equal(pending?.pending_first, original.command_id)
          assert.ok(pending.sending && !pending.session)
          if (name === 'lost-first-receipt') {
            assert.deepEqual(expected.held_first, original)
            assert.equal(log.find((e) => e.state.pending_first)?.state.pending_first, original.command_id)
            assert.deepEqual(log.find((e) => e.op === 'wait_first_receipt').state.held_first, original)
            expected = original
          } else {
            assert.equal(expected.session_id, original.session_id)
            assert.equal(expected.turn_id, original.turn_id)
          }
        }
        assert.equal(log.at(-1).state.session_id, expected.session_id)
        assert.equal(log.at(-1).state.turn_id, expected.turn_id)
        if (journey.approval) assert.equal(log.at(-1).state.saved_approval_id, expected.saved_approval_id)
      }
      if (video || journey.reopen) {
        // A reopened window can be resized intentionally by the journey.
        const resize = reopen.findIndex((step) => step.op === 'resize')
        assert.notEqual(resize, 0, 'observe window size before resizing')
        assert.deepEqual(
          log.at(resize === -1 ? -1 : resize - 1).state.window_size,
          events.at(-1).state.window_size,
          'window size changed on relaunch'
        )
      }
      for (const [i, e] of log.entries()) {
        assert.equal(e.index, i)
        assert.equal(e.op, reopen[i].op)
        assert.equal(e.protocol, protocol)
        assert.equal(e.state.page_starts, 0)
        assert.equal(e.state.pages.hosts + e.state.pages.children, 0)
        if (values.background) assert.ok(!e.state.active_window && !e.state.visible)
      }
    } finally {
      await rename(path('evidence'), path('reopened')).catch((error) => {
        if (error.code !== 'ENOENT') throw error
      })
      await rename(path('first-open'), path('evidence'))
    }
  }
  const wire = await readFile(path('trace/codex.jsonl')).catch((err) => {
    if (err.code === 'ENOENT' && (name === 'custom' || multi)) return Buffer.alloc(0)
    throw err
  })
  if (delegateWait || delegateParked || delegateApprovals || journey.taskDetails) {
    // Releasing the attachment on Quit can legitimately clean remaining terminals.
    const end = events.at(-1).state.wire_bytes_before_quit
    assert.ok(Number.isSafeInteger(end) && end > 0 && end <= wire.length, 'missing task check boundary')
    const stop = delegateWait ? events.find((e) => e.name === 'before-stop').state.wire_bytes_before_stop : end
    assert.ok(Number.isSafeInteger(stop) && stop > 0 && stop <= end)
    const during = parseLines(wire.subarray(0, stop))
    if (delegateApprovals) {
      checkChildApprovals(during, events, await lines('control/peer.jsonl'))
    } else if (delegateParked) {
      const frames = events.filter((e) => e.capture).map((e) => e.state)
      assert.equal(frames.length, 2)
      const [before, after] = frames.map((s) => s.child_detail)
      const journal = await lines('control/peer.jsonl')
      const calls = journal.filter((e) => e.stage === 'follow-b-call')
      assert.equal(calls.length, 1)
      const next = calls[0].value.reply.body.result.structuredContent
      assert.equal(before.parent, after.parent)
      assert.equal(before.session, after.session)
      assert.equal(after.session, next.session_id)
      assert.equal(after.task, next.task_id)
      assert.notEqual(before.item, after.item)
      assert.ok(!during.some((e) => e.direction === 'out' && e.message.method === 'turn/interrupt'))
    } else if (delegateWait) {
      // Only the newly reviewed A + B2 confirmation can interrupt these two Turns.
      const stopping = parseLines(wire.subarray(stop, end))
      const interrupted = stopping
        .filter((e) => e.direction === 'out' && e.message.method === 'turn/interrupt')
        .map((e) => e.message.params)
      assert.equal(interrupted.length, 2)
      // Quit can interrupt children too. Prove both requests preceded Quit.
      const release = events.find((e) => e.name === 'release-b').state
      const boundary = release.wire_bytes_before_followup
      assert.ok(Number.isSafeInteger(boundary) && boundary > 0 && boundary < end)
      const initial = parseLines(wire.subarray(0, boundary))
      const starts = (entries) =>
        entries.filter((e) => e.direction === 'out' && e.message.method === 'turn/start').map((e) => e.message.params)
      assert.equal(starts(stopping).length, 0)
      const first = starts(initial)
      assert.equal(first.length, 3)
      const parent = first[0].threadId
      const b = first.find((p) => p.input[0].text === 'Hold archive child B').threadId
      assert.equal(new Set(first.map((p) => p.threadId)).size, 3)
      for (const { direction, message } of initial) {
        if (direction !== 'out') continue
        assert.notEqual(message.method, 'thread/resume')
        if (message.method === 'thread/unsubscribe') assert.equal(message.params.threadId, parent)
      }
      const ends = (entries) =>
        entries
          .filter((e) => e.direction === 'in' && e.message.method === 'turn/completed')
          .map((e) => e.message.params)
      assert.deepEqual(
        ends(initial).map((p) => p.threadId),
        [parent]
      )
      assert.deepEqual(
        ends(during).map((p) => [p.threadId, p.turn.status]),
        [
          [parent, 'completed'],
          [b, 'completed'],
          [parent, 'completed']
        ]
      )
      assert.ok(!during.some((e) => e.direction === 'out' && e.message.method === 'turn/interrupt'))
      const all = starts(during)
      assert.equal(all.length, 5)
      const originalA = first.find((p) => p.input[0].text === 'Hold archive child A')
      assert.deepEqual(interrupted.map((p) => p.threadId).sort(), [originalA.threadId, b].sort())
      assert.ok(interrupted.every((p) => p.turnId))
      assert.notEqual(interrupted.find((p) => p.threadId === b).turnId, ends(during)[1].turn.id)
      const stopped = ends(parseLines(wire)).filter((p) => p.turn.status === 'interrupted')
      assert.deepEqual(
        stopped.map((p) => [p.threadId, p.turn.id]).sort(),
        interrupted.map((p) => [p.threadId, p.turnId]).sort()
      )
      const sequence = during.filter((e) => e.message.method === 'turn/completed' || e.message.method === 'turn/start')
      const tail = sequence.slice(4).map(({ message }) => [message.method, message.params.threadId])
      assert.deepEqual(tail.slice(0, 2), [
        ['turn/completed', b],
        ['turn/start', parent]
      ])
      assert.deepEqual(
        all.slice(3).map((p) => p.threadId),
        [parent, b]
      )
      const journal = await lines('control/peer.jsonl')
      const calls = journal.filter((e) => e.stage === 'delegate-call')
      assert.equal(calls.length, 2)
      const children = calls
        .map(({ value }) => {
          assert.equal(value.thread, parent)
          assert.equal(value.reply.status, 200)
          const child = value.reply.body.result.structuredContent
          assert.ok(child.session_id && child.task_id && child.turn_id && child.replayed === false)
          return [child.session_id, child.task_id]
        })
        .sort()
      assert.notEqual(children[0][0], children[1][0])
      assert.notEqual(children[0][1], children[1][1])
      const frames = events.filter((e) => e.capture).map((e) => e.state)
      assert.equal(frames.length, 11)
      const [dialog, waiting, cancelled, list, report, back, opened, returned, followed, refreshed, reopened] = frames
      assert.ok(dialog.session_id && dialog.turn_id && dialog.session_editing && dialog.archive_wait === null)
      assert.equal(waiting.archive_wait.state.kind, 'waiting')
      assert.equal(waiting.archive_wait.turnId, dialog.turn_id)
      assert.equal(cancelled.archive_wait, null)
      for (const frame of [dialog, waiting, cancelled, list, report, back]) {
        assert.equal(frame.session_id, dialog.session_id)
        assert.equal(frame.turn_id, dialog.turn_id)
        assert.equal(frame.active, dialog.active)
        assert.equal(frame.active_window, !values.background)
        assert.ok(!frame.archive_tab && !frame.archive_undo)
        assert.deepEqual(frame.delegate_ids.toSorted(), children)
      }
      // Scripted calls are sequential A then B. The task list and UUIDs can sort either way.
      const second = calls[1].value.reply.body.result.structuredContent
      assert.equal(list.panel_kind, 'session')
      assert.equal(back.panel_kind, 'session')
      assert.equal(back.child_detail, null)
      assert.ok(report.child_report && report.child_detail.item)
      assert.equal(report.child_detail.parent, dialog.session_id)
      assert.equal(report.child_detail.session, second.session_id)
      assert.equal(report.child_detail.task, second.task_id)
      assert.equal(opened.session_id, second.session_id)
      assert.equal(opened.turn_id, second.turn_id)
      assert.equal(opened.status, 'working')
      assert.equal(returned.session_id, dialog.session_id)
      assert.equal(returned.turn_id, dialog.turn_id)
      assert.deepEqual(returned.delegate_ids.toSorted(), children)
      for (const frame of [opened, returned]) {
        assert.equal(frame.active_window, !values.background)
        assert.ok(!frame.archive_tab && !frame.archive_undo && frame.history)
      }
      assert.deepEqual(release.child_detail, report.child_detail)
      assert.ok(all[3].input.some((part) => part.text?.includes('Delegated task ' + second.task_id + ' (')))
      const messages = journal.filter((e) => e.stage === 'follow-b-call')
      assert.equal(messages.length, 1)
      const { thread, reply } = messages[0].value
      assert.equal(thread, parent)
      assert.equal(reply.status, 200)
      const next = reply.body.result.structuredContent
      assert.equal(next.session_id, second.session_id)
      assert.ok(
        next.delivery === 'started' && next.replayed === false && next.message_id && next.task_id && next.turn_id
      )
      assert.ok(!children.some(([, task]) => task === next.task_id))
      assert.notEqual(next.turn_id, second.turn_id)
      const a = calls[0].value.reply.body.result.structuredContent
      const sibling = list.child_links.find(([session]) => session === a.session_id)
      assert.ok(sibling && sibling[1] === a.task_id && sibling[2])
      assert.deepEqual(
        list.child_links.toSorted(),
        [sibling, [second.session_id, second.task_id, report.child_detail.item]].sort()
      )
      const detail = followed.child_detail
      assert.ok(followed.child_followup && detail.item && detail.item !== report.child_detail.item)
      assert.equal(detail.parent, dialog.session_id)
      assert.equal(detail.session, next.session_id)
      assert.equal(detail.task, next.task_id)
      for (const frame of [followed, refreshed]) {
        assert.equal(frame.session_id, dialog.session_id)
        // Desktop Back restores the parent in a new tab instance.
        assert.equal(frame.active, returned.active)
        assert.notEqual(frame.turn_id, dialog.turn_id)
        assert.deepEqual(
          frame.delegate_ids.toSorted(),
          [
            [a.session_id, a.task_id],
            [next.session_id, next.task_id]
          ].sort()
        )
      }
      assert.equal(refreshed.child_detail, null)
      assert.deepEqual(refreshed.child_links.toSorted(), [sibling, [next.session_id, next.task_id, detail.item]].sort())
      assert.equal(reopened.session_id, next.session_id)
      assert.equal(reopened.turn_id, next.turn_id)
    } else {
      for (const method of ['thread/backgroundTerminals/clean', 'thread/unsubscribe']) {
        assert.ok(!during.some((e) => e.direction === 'out' && e.message.method === method), method)
      }
    }
  }
  let beforeRetry
  if (journey.twoAccounts && name !== 'initial-provider-permissions') {
    const offset = events.find((e) => e.name === 'before-send')?.state.wire_bytes_before_send
    assert.ok(Number.isSafeInteger(offset) && offset > 0 && offset < wire.length, 'missing send boundary')
    const before = parseLines(wire.subarray(0, offset))
    const work = ['thread/start', 'thread/resume', 'thread/inject_items', 'turn/start', 'turn/steer']
    assert.ok(!before.some((e) => e.direction === 'out' && work.includes(e.message.method)), 'work before Enter')
  }
  if (journey.forkProbe) {
    const offset = events.find((e) => e.name === 'before-send')?.state.wire_bytes_before_send
    assert.ok(Number.isSafeInteger(offset) && offset > 0 && offset < wire.length, 'missing fork retry boundary')
    beforeRetry = parseLines(wire.subarray(0, offset))
  }
  if (journey.retry || name === 'side-recovery') {
    const clicks = events.filter((e) => e.op === (journey.retry ? 'click_retry' : 'click_side_retry'))
    const offset = clicks.at(-1)?.state.wire_bytes_before_retry
    assert.ok(Number.isSafeInteger(offset) && offset > 0 && offset < wire.length, 'missing retry boundary')
    beforeRetry = parseLines(wire.subarray(0, offset))
  }
  if (name === 'draft-branch') {
    assert.equal(git('-C', workspace, 'branch', '--show-current').toString().trim(), 'main')
  }
  if (offlineGrant) {
    const saved = JSON.parse(await readFile(path('store/remote-host.json'), 'utf8'))
    const sample = JSON.parse(
      await readFile(resolve('crates/bytebite-code-native-client/src/host/disabled-host.json'), 'utf8')
    )
    assert.deepEqual(saved, { ...sample, grants: [], revocations: [sample.grants[0].clientId] })
  }
  let providerDispatches
  if (multi) {
    assert.equal(wire.length, 0, 'unexpected Codex activity during the Claude question')
    const prompts = await lines('control/prompts.jsonl')
    assert.equal(prompts.length, 1)
    assert.ok(prompts[0].session && prompts[0].uuid)
    const frames = events.filter((event) => event.capture).map((event) => event.state)
    assert.equal(frames.length, 2)
    const [selected, completed] = frames
    assert.ok(selected.session_id && selected.turn_id && selected.status === 'working')
    assert.deepEqual(selected.question.choices, [1, 2])
    assert.equal(completed.session_id, selected.session_id)
    assert.equal(completed.turn_id, selected.turn_id)
    assert.equal(completed.multi_answer_exact, true)
    providerDispatches = prompts.length
  } else if (submission) {
    providerDispatches = checkSubmissions(name, parseLines(wire), events)
  } else {
    providerDispatches = checkDelivery(name, parseLines(wire), events, beforeRetry)
  }
  if (journey.approval) {
    const answers = (await lines('control/peer.jsonl')).filter((e) => e.stage === 'answer')
    assert.deepEqual(
      answers.map((e) => e.value),
      [{ decision: journey.approval.decision }]
    )
    const result = join(workspace, 'approved.txt')
    if (journey.approval.decision === 'accept') assert.equal(await readFile(result, 'utf8'), 'approved\n')
    else await assert.rejects(lstat(result), { code: 'ENOENT' })
  }
  if (name === 'workspace-notice') {
    const [folder, ...extra] = await readdir(path('store/scratch'))
    assert.ok(folder && extra.length === 0, 'expected one managed workspace')
    const turn = parseLines(wire).find((e) => e.direction === 'out' && e.message.method === 'turn/start')
    assert.equal(await realpath(turn.message.params.cwd), await realpath(join(path('store/scratch'), folder)))
  }
  console.log(
    JSON.stringify({
      result: 'passed',
      steps: events.length,
      captures: events.filter((e) => e.capture).length,
      protocol,
      providerDispatches
    })
  )
} finally {
  // Coordination can fail while the driver is still waiting for a signal.
  // Reap our host before removing its private binaries, even with inherited pipes.
  if (child.pid && child.exitCode === null && child.signalCode === null) {
    const stopped = new Promise((resolve) => child.once('exit', resolve))
    child.kill('SIGTERM')
    const force = setTimeout(() => child.kill('SIGKILL'), 2000)
    await stopped
    clearTimeout(force)
  }
  clearTimeout(soft)
  clearTimeout(hard)
  if (child.exitCode !== null || child.signalCode !== null) await rm(directory, { recursive: true })
}
