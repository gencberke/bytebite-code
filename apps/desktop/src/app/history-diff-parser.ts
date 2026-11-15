/** Incremental projection of provider file-change text. Checkpoints belong to one text revision. */
export type DiffKind = 'add' | 'delete' | 'patch'
type LineKind = 'context' | 'added' | 'removed'
type Header = { stage: number; old: number; oldCount: number; next: number; nextCount: number }
type Line = { kind: LineKind; oldNumber?: number; newNumber?: number; hunk: number; lineStartByte: string }
export type DiffParserState = {
  kind: DiffKind
  offset: string
  lineStart: string
  mode: 'start' | 'header' | 'ignore' | 'content'
  header?: Header
  line?: Line
  oldNumber: number
  newNumber: number
  oldRemaining: number
  newRemaining: number
  hunk: number
  hunkHasLines: boolean
  additions: number
  deletions: number
  ended: boolean
}
export type DiffSegment = Line & {
  /** Byte offsets refer to source, including any omitted diff prefix. */
  startByte: string
  endByte: string
  text: string
  /** True only for the last segment of a logical line, including an empty final segment. */
  endOfLine: boolean
}
export type DiffParseResult = {
  state: DiffParserState
  segments: DiffSegment[]
  /** Counts are authoritative only after the complete revision has been scanned. */
  totals?: { additions: number; deletions: number }
}

const SEGMENT_BYTES = 4096

export function createDiffParser(kind: DiffKind): DiffParserState {
  return {
    kind,
    offset: '0',
    lineStart: '0',
    mode: 'start',
    oldNumber: 1,
    newNumber: 1,
    oldRemaining: 0,
    newRemaining: 0,
    hunk: 0,
    hunkHasLines: false,
    additions: 0,
    deletions: 0,
    ended: false
  }
}

// Recognize exactly the header prefix used by providerFileChange without retaining
// an arbitrarily long header. Stages 3/5/8/10 require at least one digit.
function headerChar(header: Header, char: string): 'more' | 'match' | 'reject' {
  const digit = char >= '0' && char <= '9'
  switch (header.stage) {
    case 0:
      if (char === '@') {
        header.stage = 1
        return 'more'
      }
      break
    case 1:
      if (char === ' ') {
        header.stage = 2
        return 'more'
      }
      break
    case 2:
      if (char === '-') {
        header.stage = 3
        return 'more'
      }
      break
    case 3:
      if (digit) {
        header.old = Number(char)
        header.stage = 4
        return 'more'
      }
      break
    case 4:
      if (digit) {
        header.old = header.old * 10 + Number(char)
        return 'more'
      }
      if (char === ',') {
        header.stage = 5
        return 'more'
      }
      if (char === ' ') {
        header.oldCount = 1
        header.stage = 7
        return 'more'
      }
      break
    case 5:
      if (digit) {
        header.oldCount = Number(char)
        header.stage = 6
        return 'more'
      }
      break
    case 6:
      if (digit) {
        header.oldCount = header.oldCount * 10 + Number(char)
        return 'more'
      }
      if (char === ' ') {
        header.stage = 7
        return 'more'
      }
      break
    case 7:
      if (char === '+') {
        header.stage = 8
        return 'more'
      }
      break
    case 8:
      if (digit) {
        header.next = Number(char)
        header.stage = 9
        return 'more'
      }
      break
    case 9:
      if (digit) {
        header.next = header.next * 10 + Number(char)
        return 'more'
      }
      if (char === ',') {
        header.stage = 10
        return 'more'
      }
      if (char === ' ') {
        header.nextCount = 1
        header.stage = 12
        return 'more'
      }
      break
    case 10:
      if (digit) {
        header.nextCount = Number(char)
        header.stage = 11
        return 'more'
      }
      break
    case 11:
      if (digit) {
        header.nextCount = header.nextCount * 10 + Number(char)
        return 'more'
      }
      if (char === ' ') {
        header.stage = 12
        return 'more'
      }
      break
    case 12:
      if (char === '@') {
        header.stage = 13
        return 'more'
      }
      break
    case 13:
      if (char === '@') return 'match'
      break
  }
  return 'reject'
}

/** Consume a contiguous scalar-aligned chunk; pass eof only for the final chunk. */
export function parseDiffChunk(previous: DiffParserState, text: string, eof = false): DiffParseResult {
  if (previous.ended) throw new Error('Diff parser already ended')
  const state: DiffParserState = {
    ...previous,
    header: previous.header && { ...previous.header },
    line: previous.line && { ...previous.line }
  }
  const segments: DiffSegment[] = []
  let position = BigInt(state.offset)
  let part = ''
  let partStart = position
  let partBytes = 0
  const flush = (endOfLine: boolean) => {
    if (!state.line || (!part && !endOfLine)) return
    segments.push({ ...state.line, startByte: String(partStart), endByte: String(position), text: part, endOfLine })
    part = ''
    partBytes = 0
    partStart = position
  }
  const startLine = (kind: LineKind) => {
    state.mode = 'content'
    state.hunkHasLines = true
    state.line = { kind, hunk: state.hunk, lineStartByte: state.lineStart }
    if (kind !== 'added') state.line.oldNumber = state.oldNumber++
    if (kind !== 'removed') state.line.newNumber = state.newNumber++
    if (kind === 'added') state.additions++
    if (kind === 'removed') state.deletions++
  }
  const begin = (char: string) => {
    if (state.kind !== 'patch') {
      startLine(state.kind === 'add' ? 'added' : 'removed')
      return false
    }
    if (char === '@') {
      state.mode = 'header'
      state.header = { stage: 0, old: 0, oldCount: 0, next: 0, nextCount: 0 }
      return true
    } else if (char === '+' && state.newRemaining > 0) {
      startLine('added')
      state.newRemaining--
      return true
    } else if (char === '-' && state.oldRemaining > 0) {
      startLine('removed')
      state.oldRemaining--
      return true
    } else if (char === ' ' && state.oldRemaining > 0 && state.newRemaining > 0) {
      startLine('context')
      state.oldRemaining--
      state.newRemaining--
      return true
    } else state.mode = 'ignore'
    return false
  }
  for (const char of text) {
    const point = char.codePointAt(0)!
    const bytes = point < 0x80 ? 1 : point < 0x800 ? 2 : point < 0x10000 ? 3 : 4
    if (char === '\n') {
      if (state.mode === 'start' && state.kind !== 'patch') startLine(state.kind === 'add' ? 'added' : 'removed')
      flush(true)
      position += 1n
      state.lineStart = String(position)
      state.mode = 'start'
      state.line = undefined
      state.header = undefined
      partStart = position
      continue
    }
    const skip = state.mode === 'start' ? begin(char) : false
    if (state.mode === 'header' && !skip) {
      const result = headerChar(state.header!, char)
      if (result === 'match') {
        if (state.hunkHasLines) state.hunk++
        state.hunkHasLines = false
        state.oldNumber = state.header!.old
        state.newNumber = state.header!.next
        state.oldRemaining = state.header!.oldCount
        state.newRemaining = state.header!.nextCount
        state.mode = 'ignore'
      } else if (result === 'reject') state.mode = 'ignore'
    } else if (state.mode === 'content' && !skip) {
      if (partBytes + bytes > SEGMENT_BYTES) flush(false)
      if (!part) partStart = position
      part += char
      partBytes += bytes
    }
    position += BigInt(bytes)
    if (skip) partStart = position
  }
  if (eof) {
    if (state.mode === 'content') flush(true)
    state.ended = true
  } else flush(false)
  state.offset = String(position)
  return { state, segments, ...(eof ? { totals: { additions: state.additions, deletions: state.deletions } } : {}) }
}
