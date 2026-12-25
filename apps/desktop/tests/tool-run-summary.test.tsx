import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import React from 'react'
import { createRoot } from 'react-dom/client'
import { renderToStaticMarkup } from 'react-dom/server'
import { OpenFileContext } from '../src/components/session-timeline/file-reference'
import { ToolLine } from '../src/components/session-timeline/tool-line'
import { ToolRun } from '../src/components/session-timeline/tool-run'
import type { ToolAction } from '../src/generated/contracts'
import { mcpCallTarget, toolCallPath, toolRunSummary } from '../src/components/session-timeline/tool-call-wording'
import type { ToolCallView } from '../src/components/session-timeline/timeline-view'

const call = (kind: ToolCallView['kind'], target: string, status: ToolCallView['status'] = 'succeeded') => ({
  kind,
  status,
  target
})

const runningCommand = call('command', 'cargo test', 'running')

test('a web fetch counts as a page without changing local file and web search counts', () => {
  const page = call('read', 'https://example.com/docs')
  assert.equal(
    toolRunSummary([page, call('read', 'README.md'), call('web', 'docs')], false),
    'Read 1 web page, read 1 file, searched the web'
  )
  assert.equal(toolRunSummary([call('read', 'http://example.com', 'running')], true), 'Reading 1 web page')
})

test('a folded live run names the command still running when a later read has finished', () => {
  const calls: ToolCallView[] = [
    { ...runningCommand, id: 'command', verb: 'Running', intent: 'Run the test suite' },
    { ...call('read', 'already-read.md'), id: 'read', verb: 'Read' }
  ]
  const header = renderToStaticMarkup(<ToolRun run={{ calls, live: true, summary: toolRunSummary(calls, true) }} />)
  assert.match(header, /Run the test suite/)
  assert.doesNotMatch(header, /already-read\.md/)
})

test('a folded run lists what it did with commas and no closing "and" (D-62)', () => {
  const reads = ['a.rs', 'b.rs', 'c.rs', 'd.rs'].map((path) => call('read', path))
  assert.equal(
    toolRunSummary([...reads, call('command', 'cargo test'), call('command', 'git status')], false),
    'Read 4 files, ran 2 commands'
  )
  assert.equal(
    toolRunSummary([call('list', 'src'), call('command', 'ls'), call('read', 'README.md')], false),
    'Listed 1 folder, ran 1 command, read 1 file'
  )
  assert.equal(toolRunSummary([call('read', 'a.rs')], false), 'Read 1 file')
})

test('a run counts files rather than the calls that read them', () => {
  const again = { ...call('read', 'README.md'), path: 'README.md' }
  assert.equal(toolRunSummary([again, again, call('read', 'a.md, b.md')], false), 'Read 3 files')
})

test('settled runs describe search frequency and distinguish creation from editing', () => {
  const search = call('search', 'ToolKind in crates')
  const web = call('web', 'Rust documentation')
  assert.equal(toolRunSummary([search], false), 'Searched once')
  assert.equal(toolRunSummary([search, search], false), 'Searched 2 times')
  assert.equal(toolRunSummary([web], false), 'Searched the web')
  assert.equal(toolRunSummary([web, web], false), 'Searched the web 2 times')
  assert.equal(toolRunSummary([call('create', 'a.rs'), call('edit', 'b.rs')], false), 'Created 1 file, edited 1 file')
})

test('live runs report finished work in first appearance order before active work', () => {
  const read = call('read', 'README.md')
  assert.equal(toolRunSummary([read, runningCommand], true), 'Read 1 file, running a command')
  assert.equal(
    toolRunSummary([runningCommand, read, call('command', 'git status'), call('read', 'notes.md')], true),
    'Read 2 files, ran 1 command, running a command'
  )
})

test('active calls use present tense for each family', () => {
  assert.equal(toolRunSummary([runningCommand], true), 'Running a command')
  assert.equal(toolRunSummary([runningCommand, runningCommand], true), 'Running 2 commands')
  assert.equal(toolRunSummary([call('mcp', 'docs.lookup', 'running')], true), 'Using a tool')
  const search = call('search', 'ToolKind in crates', 'running')
  const web = call('web', 'Rust documentation', 'running')
  assert.equal(toolRunSummary([search], true), 'Searching')
  assert.equal(toolRunSummary([web], true), 'Searching the web')
  assert.equal(toolRunSummary([runningCommand, web], true), 'Running a command, searching the web')
})

test('large counts use thousands separators in settled and live wording', () => {
  assert.equal(
    toolRunSummary(
      Array.from({ length: 1001 }, () => call('list', 'src')),
      false
    ),
    'Listed 1,001 folders'
  )
  assert.equal(
    toolRunSummary(
      Array.from({ length: 1001 }, () => call('search', 'use')),
      false
    ),
    'Searched 1,001 times'
  )
  assert.equal(
    toolRunSummary(
      Array.from({ length: 1001 }, () => runningCommand),
      true
    ),
    'Running 1,001 commands'
  )
})

test('failed and interrupted calls are counted while declines count only in all-declined runs', () => {
  const failed = call('command', 'cargo test', 'failed')
  const interrupted = call('read', 'README.md', 'interrupted')
  const declined = call('edit', 'a.rs', 'declined')
  assert.equal(toolRunSummary([declined, failed, interrupted], false), 'Ran 1 command, read 1 file')
  assert.equal(
    toolRunSummary([declined, failed, runningCommand, interrupted], true),
    'Ran 1 command, read 1 file, running a command'
  )
  assert.equal(toolRunSummary([declined], false), 'Did not edit 1 file')
  assert.equal(toolRunSummary([declined, declined], false), 'Did not edit 2 files')
})

test('unconfirmed outcomes keep a target for single calls and a count for mixed runs', () => {
  const unknown = call('command', 'Provider work', 'unknown')
  const read = call('read', 'README.md')
  assert.equal(toolRunSummary([unknown], false), 'Outcome unconfirmed · Provider work')
  assert.equal(toolRunSummary([read, unknown, unknown], false), 'Read 1 file, ran 2 commands · 2 outcomes unconfirmed')
  assert.equal(
    toolRunSummary([read, unknown, runningCommand], true),
    'Read 1 file, ran 1 command, running a command · 1 outcome unconfirmed'
  )
})

test('only an explicit path for a single file can link', () => {
  assert.equal(toolCallPath({ kind: 'read', path: ' docs/status.md ' }), 'docs/status.md')
  assert.equal(toolCallPath({ kind: 'create', path: '/elsewhere/a.rs' }), '/elsewhere/a.rs')
  assert.equal(toolCallPath({ kind: 'edit', path: 'README.md' }, 1), 'README.md')
  assert.equal(toolCallPath({ kind: 'edit', path: 'README.md' }, 2), undefined)
  assert.equal(toolCallPath({ kind: 'read', path: '  ' }), undefined)
  assert.equal(toolCallPath({ kind: 'read', path: 'https://example.com/a.md' }), undefined)
  assert.equal(toolCallPath({ kind: 'command', path: 'README.md' }), undefined)
  assert.equal(toolCallPath({ kind: 'search' }), undefined)
  assert.equal(toolCallPath(undefined), undefined)
})

test('a tool line displays the basename and opens only an explicitly supplied file path', async () => {
  const { window } = new JSDOM('<!doctype html><div id="root"></div>')
  const globals = { window, document: window.document, IS_REACT_ACT_ENVIRONMENT: true }
  const previous = Object.keys(globals).map(
    (name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const
  )
  for (const [name, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const container = document.querySelector('#root')!
  const root = createRoot(container)
  const opened: string[] = []
  const render = (action: ToolAction) =>
    React.act(async () =>
      root.render(
        <OpenFileContext.Provider value={{ destination: 'side-panel', open: ({ path }) => opened.push(path) }}>
          <ToolLine call={{ ...action, id: 'edit', status: 'succeeded', verb: 'Edited', path: toolCallPath(action) }} />
        </OpenFileContext.Provider>
      )
    )

  try {
    const action = { kind: 'edit', target: 'package.json' } as const
    await render({ ...action, path: 'apps/desktop/package.json' })
    const link = container.querySelector('button[title^="Open "]')
    assert.ok(link instanceof window.HTMLButtonElement)
    assert.equal(link.textContent, 'package.json')
    await React.act(async () => link.click())
    assert.deepEqual(opened, ['apps/desktop/package.json'])

    await render(action)
    assert.match(container.textContent, /package\.json/)
    assert.equal(container.querySelector('button[title^="Open "]'), null)
  } finally {
    await React.act(async () => root.unmount())
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})

test('MCP labels keep secrets and embedded URL credentials out of folded rows', () => {
  assert.equal(
    mcpCallTarget('server.run', JSON.stringify({ command: 'curl -H "Authorization: Bearer sk-secret" https://api' })),
    'server · run'
  )
  assert.equal(
    mcpCallTarget('docs.fetch', JSON.stringify({ query: 'read https://user:pass@host.test/path?token=abc' })),
    'docs · fetch · read https://host.test/path'
  )
  assert.equal(
    mcpCallTarget('linear.list_issues', JSON.stringify({ query: 'open bugs\r\nsecond line' })),
    'linear · list issues · open bugs'
  )
})
