import assert from 'node:assert/strict'
import test from 'node:test'
import React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { JSDOM } from 'jsdom'
import { ChangedFileSection } from '../src/components/changes-panel/changed-file-section'
import type { ChangedFileView } from '../src/components/changes-panel/changes-view'

test('unavailable line counts are omitted from the file disclosure accessible text', () => {
  const base: ChangedFileView = {
    id: 'binary',
    path: 'binary.bin',
    change: 'modified',
    additions: 0,
    deletions: 0,
    hunks: []
  }
  const disclosureText = (file: ChangedFileView) => {
    const dom = new JSDOM(
      renderToStaticMarkup(<ChangedFileSection file={file} expanded={false} onExpandedChange={() => {}} wrap />)
    )
    try {
      return dom.window.document.querySelector('section button')!.textContent!
    } finally {
      dom.window.close()
    }
  }
  assert.match(disclosureText({ ...base, additions: 3, deletions: 2 }), /3 added, 2 removed/)
  for (const availability of ['binary', 'large', 'conflict', 'unsupported', 'loading', 'metadata'] as const) {
    const text = disclosureText({ ...base, availability })
    assert.ok(text.includes('binary.bin'))
    assert.doesNotMatch(text, /0 added, 0 removed/, availability)
  }
})
