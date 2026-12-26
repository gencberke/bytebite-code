import type {
  ListWorkspaceDirectoryRequest,
  ReadWorkspaceFileRequest,
  WorkspaceDirectoryPage,
  WorkspaceFileContent,
  WorkspaceFileRead
} from '../generated/contracts'
import { CHUNK, MAX_FILE, decode, digest } from '../lib/remote-transfer-binary.ts'
import type { RemotePeer } from './peer'

type FileAccess = { io: RemotePeer['io']; binding: string; check(): void }

function validName(name: string) {
  return (
    !!name &&
    name !== '.' &&
    name !== '..' &&
    name.toLowerCase() !== '.git' &&
    !name.includes('\0') &&
    !/[\\/:]/.test(name)
  )
}

export async function directory(
  { io, binding, check }: FileAccess,
  { sessionId, path, cursor }: ListWorkspaceDirectoryRequest
): Promise<WorkspaceDirectoryPage> {
  if (path && !path.split('/').every(validName)) throw new Error('Invalid folder path.')
  const page = await io({ kind: 'fileList', sessionId, path, after: cursor })
  check()
  if (page.kind !== 'directory' || (page.next !== null && (!validName(page.next) || page.next === cursor)))
    throw new Error('Invalid folder page.')
  return {
    sessionId,
    path,
    workspaceBinding: binding,
    revision: null,
    nextCursor: page.next,
    totalKnown: null,
    outcome: 'ready',
    entries: page.items.map(({ name, directory }) => {
      if (!validName(name)) throw new Error('Invalid directory entry.')
      return { name, path: path ? path + '/' + name : name, kind: directory ? 'directory' : 'file', ignored: 'unknown' }
    })
  }
}

// The transfer is a host snapshot. Read at most two chunks for a preview,
// even for binary files and for links to a line beyond the preview.
function preview(bytes: Uint8Array, complete: boolean, line: number | null): WorkspaceFileContent {
  if (bytes.includes(0)) return { kind: 'binary' }
  let text: string
  try {
    // Withhold a split UTF-8 codepoint at the byte limit.
    text = new TextDecoder('utf-8', { fatal: true }).decode(bytes, { stream: !complete })
  } catch {
    return { kind: 'unsupportedEncoding' }
  }
  const limit = 10_000
  let lines = 1
  for (const match of text.matchAll(/\r\n?|\n/g)) {
    if (match.index + match[0].length === text.length) break
    if (lines === limit) {
      text = text.slice(0, match.index)
      return {
        kind: 'textWindow',
        text,
        startLine: 1,
        endLine: lines,
        eof: false,
        partialLine: false,
        clampedLine: null,
        beyondScanLimit: (line ?? 1) > lines,
        limitReason: 'lineLimit'
      }
    }
    lines++
  }
  if (!complete)
    return {
      kind: 'textWindow',
      text,
      startLine: 1,
      endLine: lines,
      eof: false,
      partialLine: !/[\r\n]$/.test(text),
      clampedLine: null,
      beyondScanLimit: (line ?? 1) > lines,
      limitReason: 'sizeLimit'
    }
  return {
    kind: 'textComplete',
    text,
    startByte: 0,
    endByte: bytes.length,
    startLine: 1,
    endLine: lines,
    totalLines: lines,
    eof: true,
    clampedLine: null,
    nextCursor: null
  }
}

export async function readPreview(
  { io, binding, check }: FileAccess,
  { sessionId, path, line, endLine }: ReadWorkspaceFileRequest
): Promise<WorkspaceFileRead> {
  const base = { sessionId, path, workspaceBinding: binding, revision: null, sizeBytes: null }
  if (!path.split('/').every(validName)) return { ...base, content: { kind: 'outsideWorkspace' } }
  if ((line !== null && line < 1) || (endLine !== null && (line === null || endLine < line)))
    return { ...base, content: { kind: 'invalidPosition' } }
  const item = await io({ kind: 'downloadStart', sessionId, path })
  if (item.kind !== 'transfer') throw new Error('File unavailable.')
  const { transferId, size, sha256 } = item
  try {
    check()
    if (
      item.path !== path ||
      item.offset !== 0 ||
      !Number.isSafeInteger(size) ||
      size < 0 ||
      size > MAX_FILE ||
      !/^[0-9a-f]{64}$/.test(sha256)
    )
      throw new Error('Invalid preview transfer.')
    const bytes = new Uint8Array(Math.min(size, 2 * CHUNK))
    for (let offset = 0; offset < bytes.length;) {
      const part = await io({ kind: 'downloadChunk', sessionId, transferId, offset })
      check()
      if (part.kind !== 'chunk' || part.offset !== offset) throw new Error('Unexpected preview offset.')
      const expected = Math.min(CHUNK, bytes.length - offset)
      const chunk = decode(part.data, expected)
      if (chunk.length !== expected || part.nextOffset !== offset + chunk.length) throw new Error('Incomplete preview.')
      bytes.set(chunk, offset)
      offset = part.nextOffset
    }
    if (size === bytes.length && (await digest(bytes.buffer)) !== sha256)
      throw new Error('Preview verification failed.')
    check()
    return { ...base, revision: sha256, sizeBytes: size, content: preview(bytes, size === bytes.length, line) }
  } finally {
    void io({ kind: 'transferCancel', sessionId, transferId, upload: false }).catch(() => {})
  }
}
