import assert from 'node:assert/strict'
import test from 'node:test'
import { updateNotes } from '../src/real-source/app-updates'

test('only the complete installation footer heading ends release notes', () => {
  const notes = '## Install\r\nImproved setup\r\n### Install or update a plugin\r\nMore changes'
  assert.equal(updateNotes(notes), notes)
  for (const footer of ['## Install or update', '### Install or update ###  ']) {
    assert.equal(updateNotes(notes + '\r\n' + footer + '\r\nDownloads'), notes)
  }
})

test('installation headings inside backtick and tilde fences stay in the notes', () => {
  for (const fence of ['````', '~~~~']) {
    const notes = ['Example', fence + 'md', fence.slice(1), '### Install or update', fence, 'After'].join('\n')
    assert.equal(updateNotes(notes + '\n### Install or update\nDownloads'), notes)
  }
})
