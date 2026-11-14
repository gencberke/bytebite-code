import { createContext } from 'react'

/** A file, and optionally a line, that a reply points at (X21). */
export type FileReference = { path: string; line?: number; column?: number }

/**
 * Opens a file reference in the user's editor (CL11). The screen provides it; without one,
 * references still read as links but do nothing.
 */
export const OpenFileContext = createContext<((reference: FileReference) => void) | undefined>(undefined)

/** A markdown link target that is not a web or mail address: `src/a.rs`, `src/a.rs#L42`, `src/a.rs:42`. */
export function parseFileHref(href: string | undefined): FileReference | undefined {
  // `README.md:3` looks like a scheme to a URL parser, so only real address forms are excluded.
  if (!href || href.includes('://') || /^(mailto|tel):/i.test(href) || href.startsWith('#')) return undefined
  let decoded: string
  try {
    decoded = decodeURI(href)
  } catch {
    return undefined
  }
  const anchor = /^(.*)#L(\d+)(?:-L?\d+)?$/.exec(decoded)
  if (anchor?.[1]) return { path: anchor[1], line: Number(anchor[2]) }
  return parsePathWithLine(decoded) ?? { path: decoded }
}

/**
 * Inline code that is a path with a line, as Codex writes them: `src/a.rs:42` or `src/a.rs:42:7`.
 * Only a path with an extension and a line counts, so ordinary code stays code.
 */
export function parsePathWithLine(text: string): FileReference | undefined {
  if (text.includes('://')) return undefined
  const match = /^(\S[^\r\n]*\.\w+):(\d+)(?::(\d+))?$/.exec(text)
  return match?.[1]
    ? { path: match[1], line: Number(match[2]), ...(match[3] ? { column: Number(match[3]) } : {}) }
    : undefined
}

export function fileReferenceLabel({ path, line, column }: FileReference): string {
  return line === undefined ? path : `${path}, line ${line}${column === undefined ? '' : `, column ${column}`}`
}
