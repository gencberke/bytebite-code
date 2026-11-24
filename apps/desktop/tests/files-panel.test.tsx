import assert from 'node:assert/strict'
import test from 'node:test'
import React from 'react'

import { renderToStaticMarkup } from 'react-dom/server'
import { TooltipProvider } from '../src/components/ui/tooltip'
import { FileViewer } from '../src/components/files-panel/file-viewer'
import { workspaceFileView } from '../src/screens/file-viewer-mapping'
import { workspaceTreeView } from '../src/screens/workspace-files-mapping'
import type { FileRead } from '../src/app-source/workspace-files-source'
import type { WorkspaceFileContent } from '../src/generated/contracts'

const path = '/elsewhere/a.png'
const preview = (content: WorkspaceFileContent, deleted = false): FileRead => ({
  result: { path, sizeBytes: 42 * 1024, sessionId: 's', workspaceBinding: 'b', revision: 'r', content },
  deleted,
  pending: false,
  wrap: false,
  mode: 'source'
})
const markup = (content: WorkspaceFileContent, deleted?: boolean) =>
  renderToStaticMarkup(
    <TooltipProvider>
      <FileViewer
        view={workspaceFileView({ path }, preview(content, deleted), 'cursor')}
        onRetry={() => {}}
        onOpenInEditor={() => {}}
      />
    </TooltipProvider>
  )

test('the file viewer labels boundaries and distinguishes missing from a confirmed deletion', () => {
  const cases: [WorkspaceFileContent, RegExp, boolean][] = [
    [{ kind: 'binary' }, /Binary file, 42 KB/, false],
    [{ kind: 'missing' }, /could not be found/, true],
    [{ kind: 'outsideWorkspace' }, /Outside this Session/, false],
    [{ kind: 'unsupportedEncoding' }, /supported UTF-8/, false],
    [{ kind: 'unsupportedImage', reason: 'svg' }, /SVG previews are unavailable/, false],
    [{ kind: 'unsupportedImage', reason: 'encodedLimit' }, /too large/, false],
    [{ kind: 'unsupportedImage', reason: 'pixelLimit' }, /too many pixels/, false],
    [{ kind: 'unsupportedImage', reason: 'decodeFailed' }, /corrupt or uses an unsupported format/, false],
    [{ kind: 'symlink' }, /Symbolic links/, false],
    [{ kind: 'isDirectory' }, /path is a folder/, false],
    [{ kind: 'restrictedPath' }, /path is restricted/, false],
    [{ kind: 'invalidPosition' }, /position is invalid/, false],
    [{ kind: 'workspaceUnavailable' }, /workspace is unavailable/, true],
    [{ kind: 'timedOut' }, /timed out/, true],
    [{ kind: 'ioError' }, /Could not read this file/, true],
    [{ kind: 'staleCursor' }, /file changed while/, true]
  ]
  for (const [content, message, retry] of cases) {
    const html = markup(content)
    assert.match(html, message)
    assert.equal(html.includes('>Retry</button>'), retry)
    assert.equal(html.includes('aria-label="Open in Cursor"'), content.kind !== 'missing')
  }
  assert.match(markup({ kind: 'missing' }, true), /Deleted from the workspace/)
  const outside = markup({ kind: 'outsideWorkspace' })
  assert.match(outside, /title="\/elsewhere\/a.png"/)
  assert.doesNotMatch(outside, /42 KB/)
})

test('a verified image uses its local data and carries the still-frame notice', () => {
  const html = markup({
    kind: 'image',
    mimeType: 'image/png',
    dataBase64: 'aGVsbG8=',
    width: 1280,
    height: 720,
    animated: true
  })
  assert.match(html, /src="data:image\/png;base64,aGVsbG8="/)
  assert.match(html, /PNG · 1280 × 720 · 42 KB · Still frame/)
})

test('complete text clamps the highlight without changing the document', () => {
  const view = workspaceFileView(
    { path: 'code.ts', line: 20, endLine: 30 },
    preview({
      kind: 'textComplete',
      text: 'first\nsecond',
      startByte: 0,
      endByte: 12,
      startLine: 1,
      endLine: 2,
      totalLines: 2,
      eof: true,
      clampedLine: null,
      nextCursor: null
    })
  )
  assert.equal(view.state.kind, 'complete')
  assert.equal(view.state.text, 'first\nsecond')
  assert.deepEqual(view.state.highlight, { from: 2, to: 2 })
  assert.match(view.notices?.join(' ') ?? '', /past the end/)
})

test('an expired folder refresh keeps the previous rows and offers Retry', () => {
  const state = workspaceTreeView({
    scrollTop: 0,
    expanded: new Set(),
    folders: new Map([
      [
        '',
        {
          pending: false,
          error: 'timedOut',
          page: {
            sessionId: 's',
            path: '',
            workspaceBinding: 'b',
            revision: 'r',
            nextCursor: null,
            totalKnown: 1,
            outcome: 'ready',
            entries: [{ name: 'retained', path: 'retained', kind: 'file', ignored: 'ignored' }]
          }
        }
      ]
    ])
  })
  assert.equal(state.kind, 'ready')
  assert.equal(state.rows[0]?.ignored, true)
  assert.match(state.rows[1]?.name ?? '', /Showing its previous contents/)
  assert.equal(state.rows[1]?.action?.kind, 'retry')
})
