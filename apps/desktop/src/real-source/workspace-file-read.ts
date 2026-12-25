import type { WorkspaceFilePreview } from '../app-source/workspace-files-source'
import type { ReadWorkspaceFileRequest, WorkspaceFileRead } from '../generated/contracts'

export type FileQuery = (request: ReadWorkspaceFileRequest) => Promise<WorkspaceFileRead>

// Convert once after the caller confirms this read is still current.
// Older WebViews render the original data URL without a JS byte loop.
export function previewResult(result: WorkspaceFileRead, previous?: WorkspaceFilePreview): WorkspaceFilePreview {
  const image = result.content
  if (image.kind === 'imageUnchanged') {
    if (
      previous?.content.kind !== 'image' ||
      previous.content.sourceSha256 !== image.sourceSha256 ||
      previous.sessionId !== result.sessionId ||
      previous.path !== result.path ||
      !previous.workspaceBinding ||
      previous.workspaceBinding !== result.workspaceBinding
    )
      throw new Error('No matching verified image for this workspace file.')
    return { ...result, content: previous.content }
  }
  if (image.kind !== 'image' || !('fromBase64' in Uint8Array) || typeof Uint8Array.fromBase64 !== 'function')
    return result
  const { dataBase64, ...metadata } = image
  const blob = new Blob([Uint8Array.fromBase64(dataBase64)], { type: image.mimeType })
  return { ...result, content: { ...metadata, blob } }
}

export async function readFile(query: FileQuery, request: ReadWorkspaceFileRequest): Promise<WorkspaceFileRead> {
  const { line, endLine } = request
  const invalid = (line !== null && line <= 0) || (endLine !== null && (line === null || endLine < line))
  // The wire uses u32. Zero is its invalid-position representation.
  if (invalid)
    return query({ ...request, line: Math.max(0, line ?? 0), endLine: endLine === null ? null : Math.max(0, endLine) })
  const whole = { ...request, line: null, endLine: null }
  for (let attempt = 0; attempt < 2; attempt++) {
    const first = await query(whole)
    const content = first.content
    if (content.kind === 'textWindow' && line !== null && (line > 1 || (endLine ?? line) > content.endLine)) {
      const window = await query(request)
      if (window.path !== first.path || window.workspaceBinding !== first.workspaceBinding) throw new Error()
      return window
    }
    if (content.kind === 'staleCursor') continue
    if (content.kind !== 'textComplete' || !content.nextCursor) return first
    let piece = content
    const text = [piece.text]
    while (piece.nextCursor) {
      const next = await query({ ...whole, cursor: piece.nextCursor })
      if (next.path !== first.path || next.workspaceBinding !== first.workspaceBinding) throw new Error()
      if (next.content.kind === 'staleCursor') break
      if (next.content.kind !== 'textComplete') return next
      if (next.revision !== first.revision || next.content.startByte !== piece.endByte) break
      if (next.content.endByte <= piece.endByte) throw new Error()
      piece = next.content
      text.push(piece.text)
    }
    if (!piece.nextCursor) {
      return {
        ...first,
        content: { ...piece, startLine: content.startLine, startByte: content.startByte, text: text.join('') }
      }
    }
  }
  throw new Error('Workspace file changed during the read.')
}
