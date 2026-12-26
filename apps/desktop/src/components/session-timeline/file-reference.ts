import { createContext } from 'react'

/** A literal file path and optional one-based position. */
export type FileReference = { path: string; line?: number; endLine?: number; column?: number }
export const OpenFileContext = createContext<
  | {
      destination: 'side-panel' | 'editor' | 'preview'
      open(reference: FileReference): void
      offerDownload?(path: string): void
    }
  | undefined
>(undefined)

/** Where a file link leads, after "Open <file>". */
export const fileDestinations = {
  'side-panel': 'in the side panel',
  editor: 'in your editor',
  preview: 'in a larger view'
}

const urlScheme = /^[a-z][a-z0-9+.-]*:/i
/** A drive (`C:/`, `C:\`, or its Markdown encoding `C:%5C`), which looks like a one-letter URL scheme. */
export const windowsDriveHref = /^[a-z]:(?:[\\/]|%5c|%2f)/i
export const windowsDrivePath = /^[a-z]:[\\/]/i
/** `file:///C:/a` and `file:///a` name `C:/a` and `/a`. A URL that names a host is left alone. */
const fileUrlPrefix = /^file:\/\/(?:\/(?=[a-z](?::|%3a)(?:[\\/]|%5c|%2f))|(?=\/[^\\/]))/i
const nonLocal = (value: string) => /^\s*[/\\]{2}/.test(value) || value.includes('://')
const position = (value: string) => {
  const number = Number(value)
  return number > 0 && number <= 0xffff_ffff ? number : undefined
}

function withPosition(path: string, lineText: string, columnText?: string): FileReference | undefined {
  const line = position(lineText)
  const column = columnText === undefined ? undefined : position(columnText)
  if (line === undefined || (columnText !== undefined && column === undefined)) return undefined
  return { path, line, ...(column === undefined ? {} : { column }) }
}

/** Markdown destinations can encode literal colons, hash signs and spaces in the filesystem path. */
export function parseFileHref(destination: string | undefined): FileReference | undefined {
  const href = destination?.replace(fileUrlPrefix, '')
  if (!href || /^\s*#/.test(href) || nonLocal(href)) return undefined
  const anchor = /^(.*)#L(\d+)(?:-L?(\d+))?$/.exec(href)
  if (!anchor && /#L(?:[+-]?\d|$)/.test(href)) return undefined
  const suffix = /^(.*?):(\d+)(?::(\d+))?$/.exec(href)
  const isDriveHref = windowsDriveHref.test(href)
  // A position on a dotted basename (README.md:42) or a Windows drive path also looks like a URL scheme.
  if (urlScheme.test(href) && !isDriveHref && (!suffix || !/\.[a-z\d_+-]+$/i.test(suffix[1] ?? ''))) return undefined

  const pathText = anchor?.[1] ?? suffix?.[1] ?? href
  let path: string
  try {
    path = decodeURIComponent(pathText)
  } catch {
    return undefined
  }
  if (!path || nonLocal(path) || path.includes('\0')) return undefined
  if (isDriveHref && !windowsDrivePath.test(path)) return undefined
  if (anchor?.[2]) {
    const line = position(anchor[2])
    const endLine = anchor[3] === undefined ? undefined : position(anchor[3])
    if (line === undefined || (anchor[3] !== undefined && (endLine === undefined || endLine < line))) return
    return endLine === undefined ? { path, line } : { path, line, endLine }
  }
  if (suffix?.[2]) return withPosition(path, suffix[2], suffix[3])
  return { path }
}

/** Inline code must look like a filename with a position. Its text is already literal. */
export function parsePathWithLine(text: string): FileReference | undefined {
  if (nonLocal(text)) return undefined
  const match = /^(\S[^\r\n]*\.\w+):(\d+)(?::(\d+))?$/.exec(text)
  return match?.[1] && match[2] ? withPosition(match[1], match[2], match[3]) : undefined
}

export function fileReferenceLabel({ path, line, endLine, column }: FileReference): string {
  if (endLine !== undefined && endLine !== line) return `${path}, lines ${line}–${endLine}`
  return line === undefined ? path : `${path}, line ${line}${column === undefined ? '' : `, column ${column}`}`
}
