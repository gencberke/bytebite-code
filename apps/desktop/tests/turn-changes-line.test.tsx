import assert from 'node:assert/strict'
import test from 'node:test'
import React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { JSDOM } from 'jsdom'
import { TurnChangesLine } from '../src/components/session-timeline/turn-changes-line'
import type { TurnChanges } from '../src/generated/contracts'
import { turnChangesView } from '../src/screens/turn-changes-mapping'

const edited = {
  status: 'measured',
  kind: 'edited',
  fileCount: 1,
  singlePath: 'a folder/[report] → draft.txt',
  additions: 42,
  deletions: 11
} as const

test('Turn changes renders literal paths, grouped counts and only positive sides', () => {
  const cases: [TurnChanges, string, string][] = [
    [edited, `Edited ${edited.singlePath}+42−11`, `Edited ${edited.singlePath}, 42 added, 11 removed`],
    [
      { ...edited, kind: 'added', fileCount: 1234, singlePath: undefined, additions: 12000, deletions: 0 },
      'Created 1,234 files+12,000',
      'Created 1,234 files, 12,000 added'
    ],
    [
      { ...edited, kind: 'deleted', additions: 0 },
      `Deleted ${edited.singlePath}−11`,
      `Deleted ${edited.singlePath}, 11 removed`
    ],
    [{ ...edited, additions: 0, deletions: 0 }, `Edited ${edited.singlePath}`, `Edited ${edited.singlePath}`]
  ]
  for (const [changes, text, spoken] of cases) {
    const dom = new JSDOM(
      renderToStaticMarkup(<TurnChangesLine changes={turnChangesView(changes)} onOpen={() => {}} />)
    )
    try {
      const button = dom.window.document.querySelector('button')
      assert.ok(button)
      assert.equal(button.textContent, text)
      assert.equal(button.getAttribute('aria-label'), `${spoken}. Open in Changes`)
    } finally {
      dom.window.close()
    }
  }
})

test('Turn changes omits the row unless a nonzero measurement is saved', () => {
  const cases: (TurnChanges | undefined)[] = [
    undefined,
    { status: 'measured', fileCount: 0, additions: 0, deletions: 0 },
    { status: 'pending' },
    { status: 'unavailable', reason: 'nonGit' },
    { status: 'ambiguous' }
  ]
  for (const changes of cases) {
    assert.equal(renderToStaticMarkup(<TurnChangesLine changes={turnChangesView(changes)} onOpen={() => {}} />), '')
  }
})

test('the Changes button activates by click, Enter and Space', async () => {
  const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = { window, document: window.document, IS_REACT_ACT_ENVIRONMENT: true }
  const previous = Object.keys(globals).map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const)
  for (const [key, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, key, { configurable: true, value })
  }
  try {
    const { createRoot } = await import('react-dom/client')
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    let opened = 0
    try {
      await React.act(async () =>
        root.render(<TurnChangesLine changes={turnChangesView(edited)} onOpen={() => opened++} />)
      )
      const button = container.querySelector('button')!
      await React.act(async () => button.click())
      assert.equal(opened, 1)
      button.focus()
      for (const [key, expected] of [
        ['Enter', 2],
        [' ', 3]
      ] as const) {
        // jsdom does not perform native button keyboard activation.
        const init = { key, bubbles: true, cancelable: true }
        const down = button.dispatchEvent(new window.KeyboardEvent('keydown', init))
        const up = button.dispatchEvent(new window.KeyboardEvent('keyup', init))
        if (key === 'Enter' ? down : down && up) await React.act(async () => button.click())
        assert.equal(opened, expected)
        assert.equal(window.document.activeElement, button)
      }
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    dom.window.close()
    for (const [key, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor)
      else Reflect.deleteProperty(globalThis, key)
    }
  }
})
