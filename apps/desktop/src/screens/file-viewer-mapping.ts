import type { EditorPreference } from '@/app-source/settings-source'
import type { FileRead, FileTarget } from '@/app-source/workspace-files-source'
import type { FileViewerView } from '@/components/files-panel/files-view'
import {
  endOfFileNotice,
  fileMessages,
  fileSize,
  imageDetail,
  imageFailures,
  partialLineNotice,
  scanLimitNotice,
  shrankNotice
} from '@/components/files-panel/files-wording'
import type { WorkspaceFileContent } from '@/generated/contracts'

const format = { 'image/png': 'PNG', 'image/jpeg': 'JPEG', 'image/gif': 'GIF', 'image/webp': 'WebP' }

function fileState(
  target: FileTarget,
  file: FileRead | undefined,
  notices: string[],
  unavailable: boolean
): FileViewerView['state'] {
  if (unavailable) return { kind: 'message', message: fileMessages.workspaceUnavailable, retry: true }
  const result = file?.result
  if (!result)
    return file?.failed
      ? { kind: 'error', message: fileMessages.ioError }
      : file?.deleted && !file.pending
        ? { kind: 'deleted' }
        : { kind: 'loading' }
  const content = result.content
  const size = result.sizeBytes === null ? undefined : fileSize(result.sizeBytes)
  switch (content.kind) {
    case 'textComplete': {
      const total = content.totalLines ?? content.endLine
      const from = target.line === undefined ? undefined : Math.min(target.line, total)
      if (from !== undefined && from < target.line!) notices.push(endOfFileNotice(from))
      if (file.anchor && file.anchor.line > total) notices.push(shrankNotice)
      return {
        kind: 'complete',
        text: content.text,
        total,
        highlight: from === undefined ? undefined : { from, to: Math.min(target.endLine ?? from, total) },
        mode: /\.(md|markdown|mdx)$/i.test(target.path) ? file.mode : undefined
      }
    }
    case 'textWindow': {
      if (content.beyondScanLimit) return { kind: 'message', message: scanLimitNotice, editor: true }
      if (content.partialLine) notices.push(partialLineNotice)
      if (content.clampedLine !== null) notices.push(endOfFileNotice(content.clampedLine))
      if (content.eof && file.anchor && file.anchor.line > content.endLine) notices.push(shrankNotice)
      const from = content.clampedLine ?? target.line
      return {
        kind: 'text',
        lines: content.text
          .split(/\r\n|\r|\n/)
          .slice(0, content.endLine - content.startLine + 1)
          .map((text, index) => ({ text, number: content.startLine + index })),
        plain: { from: content.startLine, to: content.endLine },
        highlight: from === undefined ? undefined : { from, to: Math.min(target.endLine ?? from, content.endLine) }
      }
    }
    case 'image': {
      if (!Object.hasOwn(format, content.mimeType)) return { kind: 'message', message: imageFailures.decodeFailed }
      const label = format[content.mimeType as keyof typeof format]
      if (!label || !size) return { kind: 'message', message: imageFailures.decodeFailed }
      return {
        kind: 'image',
        ...('blob' in content
          ? { blob: content.blob }
          : { url: `data:${content.mimeType};base64,${content.dataBase64}` }),
        detail: imageDetail(
          /\.svg$/i.test(target.path) ? 'SVG' : label,
          content.width,
          content.height,
          size,
          content.animated
        )
      }
    }
    case 'imageUnchanged':
      // A conditional response without a matching local body cannot be displayed.
      return { kind: 'message', message: fileMessages.ioError, retry: true }
    case 'preview':
      return file.location && result.sizeBytes !== null
        ? { kind: 'preview', format: content.format, size: result.sizeBytes, location: file.location }
        : { kind: 'message', message: fileMessages.ioError, retry: true }
    case 'table':
      return content
    case 'binary':
      return size ? { kind: 'binary', detail: size } : { kind: 'message', message: fileMessages.ioError }
    case 'missing':
      if (file.deleted) return { kind: 'deleted' }
      return { kind: 'message', message: file.absent ? fileMessages.absent : fileMessages.missing, retry: true }
    case 'outsideWorkspace':
      return { kind: 'outside' }
    case 'unsupportedImage':
      return { kind: 'message', message: imageFailures[content.reason] }
    default:
      return { kind: 'message', message: fileMessages[content.kind], retry: retryable(content.kind) }
  }
}

function retryable(kind: WorkspaceFileContent['kind']) {
  return ['workspaceUnavailable', 'timedOut', 'ioError', 'staleCursor'].includes(kind)
}

export function workspaceFileView(
  target: FileTarget,
  file: FileRead | undefined,
  editor?: EditorPreference | null,
  unavailable = false
): FileViewerView {
  const notices: string[] = []
  return {
    path: file?.result?.path ?? target.path,
    wrap: file?.wrap ?? false,
    editor: editor === 'cursor' ? 'Cursor' : editor === 'vscode' ? 'VS Code' : 'default app',
    state: fileState(target, file, notices, unavailable),
    notices,
    canToggleTable:
      /\.[ct]sv$/i.test(target.path) &&
      !!file?.result &&
      !unavailable &&
      (file.result.content.kind === 'table' ||
        (!!file.tableSource &&
          (file.result.sizeBytes ?? Infinity) <= 1024 * 1024 &&
          (file.result.content.kind === 'textComplete' || file.result.content.kind === 'textWindow'))),
    canOpen: file?.result?.content.kind !== 'missing'
  }
}
