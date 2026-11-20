import type { HistoryReader } from '../app-source/history-reader'
import type { QuestionRequest as MockQuestion } from '../app-source/conversation-source'
import type {
  ApprovalRequest,
  HistoryFileChange,
  HistoryItem,
  HistoryPage,
  HistoryQuestionAnswer,
  HistoryQuestionSelection,
  HistoryReadErrorCode,
  HistoryRequest,
  HistoryTextRef,
  HistoryTextValue,
  HistoryTextWindow,
  HistoryWindow,
  Item,
  Session,
  Turn,
  TurnOverview
} from '../generated/contracts'
import type { MockWorld } from './mock-world'

const encoder = new TextEncoder()
const decoder = new TextDecoder()
const bytes = (value: unknown) => encoder.encode(JSON.stringify(value)).length
// Content-based revisions avoid mutable read caches and remain stable across unrelated events.
function revision(text: string) {
  let a = 2166136261,
    b = 5381
  for (let i = 0; i < text.length; i++) {
    a = Math.imul(a ^ text.charCodeAt(i), 16777619)
    b = Math.imul(b, 33) ^ text.charCodeAt(i)
  }
  return `${text.length.toString(36)}-${(a >>> 0).toString(36)}-${(b >>> 0).toString(36)}`
}
function token(value: unknown) {
  return encodeURIComponent(JSON.stringify(value))
}
function untoken(value: string): unknown {
  if (value.length > 4096) throw new Error('Invalid token')
  return JSON.parse(decodeURIComponent(value))
}
function prefix(text: string, max: number) {
  const data = encoder.encode(text)
  let end = Math.min(max, data.length)
  while (end < data.length && (data[end]! & 0xc0) === 0x80) end--
  return decoder.decode(data.subarray(0, end))
}
type Part = { id: string; position: number }
type Cursor = { epoch: string; session: string; scope: string; boundary: number; revision: string | null }
type TextKey = { epoch: string; session: string; path: string[] }

/** Stateless bounded projections over the mock world; reads never mutate it. */
export function createMockHistoryReader(world: MockWorld): HistoryReader & {
  project: {
    turn(sessionId: string, turnId: string): TurnOverview
    item(sessionId: string, itemId: string): HistoryItem
    request(sessionId: string, requestId: string): { history: HistoryRequest; request: ApprovalRequest | null }
  }
} {
  function fail(code: HistoryReadErrorCode, sessionId: string, entityId: string | null, message: string): never {
    throw { code, sessionId, entityId, message }
  }
  function session(id: string) {
    const value = world.sessions.get(id)
    if (!value) fail('sessionNotFound', id, null, 'Session not found')
    return value!
  }
  function turn(s: Session, id: string) {
    const value = s.turns.find((row) => row.id === id)
    if (!value) fail('entityNotFound', s.id, id, 'Turn not found')
    return value!
  }
  function item(s: Session, id: string) {
    const value = s.items.find((row) => row.id === id && s.turns.some((t) => t.id === row.turnId))
    if (!value) fail('entityNotFound', s.id, id, 'Item not found')
    return value!
  }
  function questions(s: Session) {
    return (world.conversation?.read().questions ?? []).filter(
      (q) => q.sessionId === s.id && s.turns.some((t) => t.id === q.turnId)
    )
  }
  function request(s: Session, id: string): ApprovalRequest {
    const approval = s.requests.find((r) => r.id === id && s.turns.some((t) => t.id === r.turnId))
    const mock = questions(s).find((q) => q.id === id)
    if (!approval && !mock) fail('entityNotFound', s.id, id, 'Request not found')
    return approval ?? pendingQuestion(mock!)
  }
  function value(s: Session, path: string[], text: string): HistoryTextValue {
    const preview = prefix(text, 512)
    return {
      preview,
      complete: preview === text,
      byteLength: String(encoder.encode(text).length),
      textRef: {
        id: token({ epoch: world.snapshot().epoch, session: s.id, path }),
        revision: revision(text)
      }
    }
  }
  function historyItem(s: Session, row: Item): HistoryItem {
    const base = ['item', row.id]
    return {
      id: row.id,
      sessionId: s.id,
      turnId: row.turnId,
      position: row.position,
      kind: row.kind,
      completed: row.completed,
      createdAtMs: row.createdAtMs,
      text: value(s, [...base, 'text'], row.text),
      work: row.work
        ? {
            title: value(s, [...base, 'title'], row.work.title),
            status: row.work.status,
            output: value(s, [...base, 'output'], row.work.output),
            outputDroppedBytes: row.work.outputDroppedBytes,
            changeCount: row.work.changes.length
          }
        : null
    }
  }
  function allRequests(s: Session, turnId: string): ApprovalRequest[] {
    return [
      ...s.requests.filter((r) => r.turnId === turnId),
      ...questions(s)
        .filter((q) => q.turnId === turnId)
        .map(pendingQuestion)
    ].sort((a, b) => Number(a.id.split('-').at(-1)) - Number(b.id.split('-').at(-1)))
  }
  function overview(s: Session, row: Turn): TurnOverview {
    const items = s.items.filter((i) => i.turnId === row.id).sort((a, b) => a.position - b.position)
    const user = items.find((i) => i.kind === 'userMessage')
    if (!user) fail('entityNotFound', s.id, row.id, 'Turn has no user message')
    const final =
      row.status === 'working' || row.status === 'stopping'
        ? undefined
        : items.findLast((i) => i.kind === 'assistantMessage' && i.completed)
    const base = ['turn', row.id]
    return {
      id: row.id,
      sessionId: s.id,
      position: row.position,
      status: row.status,
      startedAtMs: row.startedAtMs,
      settledAtMs: row.settledAtMs,
      modelProvider: value(s, [...base, 'provider'], row.modelSelection.provider),
      modelId: value(s, [...base, 'model'], row.modelSelection.model),
      modelEffort: row.modelSelection.effort === null ? null : value(s, [...base, 'effort'], row.modelSelection.effort),
      runtimeMode: value(s, [...base, 'runtime'], row.runtimeMode),
      error: row.error === null ? null : value(s, [...base, 'error'], row.error),
      failureDetail: row.failureDetail,
      userMessage: historyItem(s, user!),
      finalAssistantMessage: final ? historyItem(s, final) : null,
      itemCount: items.length,
      requestCount: allRequests(s, row.id).length,
      noticeCount: items.filter((i) => i.kind === 'notice').length,
      planCount: items.filter((i) => i.kind === 'plan').length,
      hasUnfinishedContent: items.some((i) => !i.completed),
      hasUnfinishedMessageContent: items.some(
        (i) => !i.completed && (i.kind === 'assistantMessage' || i.kind === 'reasoning')
      )
    }
  }
  function historyRequest(s: Session, r: ApprovalRequest, position: number): HistoryRequest {
    const selected = r.options.find((o) => o.id === r.selectedOption)
    return {
      id: r.id,
      turnId: r.turnId,
      itemId: r.itemId,
      position,
      status: r.status,
      isQuestion: r.question !== null,
      hasSelectedOption: r.selectedOption !== null,
      responseSubmitted: r.responseSubmitted,
      uncertain: r.uncertain,
      title: value(s, ['request', r.id, 'title'], r.title),
      subject: value(s, ['request', r.id, 'subject'], r.subject),
      selectedOptionLabel: selected ? value(s, ['request', r.id, 'selected'], selected.label) : null,
      questionCount: r.question?.questions.length ?? 0,
      hasAnswers: !!r.question?.answers?.length
    }
  }
  function page<T extends Part>(
    s: Session,
    parentId: string | null,
    scope: string,
    rows: T[],
    window: HistoryWindow,
    collectionRevision: string | null = null
  ): HistoryPage<T> {
    const snapshot = world.snapshot(),
      ordered = [...rows].sort((a, b) => a.position - b.position)
    let start = 0,
      end = ordered.length
    if (window.kind === 'around') {
      const index = ordered.findIndex((row) => row.id === window.anchorId)
      if (index < 0) fail('entityNotFound', s.id, window.anchorId, 'Anchor not found')
      start = index
    } else if (window.kind === 'before' || window.kind === 'after') {
      let cursor: Cursor
      try {
        cursor = untoken(window.cursor) as Cursor
      } catch {
        return fail('invalidCursor', s.id, parentId, 'Invalid cursor')
      }
      if (!cursor || typeof cursor.epoch !== 'string') fail('invalidCursor', s.id, parentId, 'Invalid cursor')
      if (cursor.epoch !== snapshot.epoch) fail('expiredCursor', s.id, parentId, 'Cursor expired')
      if (cursor.session !== s.id || cursor.scope !== scope || !Number.isInteger(cursor.boundary))
        fail('invalidCursor', s.id, parentId, 'Cursor has a different scope')
      if (cursor.revision !== collectionRevision) fail('staleContent', s.id, parentId, 'Collection changed')
      if (window.kind === 'before') end = ordered.findIndex((row) => row.position >= cursor.boundary)
      else start = ordered.findIndex((row) => row.position > cursor.boundary)
      if (end < 0) end = ordered.length
      if (start < 0) start = ordered.length
    }
    const limit = parentId === null ? (window.kind === 'before' || window.kind === 'after' ? 1 : 3) : 100
    const backward = window.kind === 'latest' || window.kind === 'before'
    if (backward) start = Math.max(start, end - limit)
    else end = Math.min(end, start + limit)
    const cursor = (boundary: number) =>
      token({ epoch: snapshot.epoch, session: s.id, scope, boundary, revision: collectionRevision })
    const build = (): HistoryPage<T> => {
      const entries = ordered.slice(start, end)
      return {
        epoch: snapshot.epoch,
        sequence: snapshot.sequence,
        sessionId: s.id,
        parentId,
        collectionRevision,
        entries,
        beforeCursor: entries.length ? cursor(entries[0]!.position) : null,
        afterCursor: entries.length ? cursor(entries.at(-1)!.position) : null,
        hasOlder: entries.length > 0 && start > 0,
        hasNewer: entries.length > 0 && end < ordered.length
      }
    }
    let result = build()
    while (bytes(result) > 256 * 1024 && end - start > 1) {
      if (backward) start++
      else end--
      result = build()
    }
    if (bytes(result) > 256 * 1024) fail('storageUnavailable', s.id, parentId, 'Projection exceeds page budget')
    return result
  }
  function question(s: Session, requestId: string, questionId: string) {
    const r = request(s, requestId),
      q = r.question
    const visible = r.status === 'resolved' || !!q?.answers?.length
    const row = visible ? q?.questions.find((entry) => entry.id === questionId) : undefined
    if (!row) fail('entityNotFound', s.id, questionId, 'Question not found')
    return { row: row!, answer: q!.answers?.find((entry) => entry.questionId === questionId) }
  }
  function change(s: Session, itemId: string, changeId: string) {
    const work = item(s, itemId).work
    let key: { index: number; revision: string }
    try {
      key = untoken(changeId) as typeof key
    } catch {
      return fail('entityNotFound', s.id, changeId, 'Change not found')
    }
    if (!work || !Number.isInteger(key.index) || key.index < 0 || key.index >= work.changes.length)
      fail('entityNotFound', s.id, changeId, 'Change not found')
    const current = revision(JSON.stringify(work.changes))
    if (key.revision !== current) fail('staleContent', s.id, changeId, 'File list changed')
    return work.changes[key.index]!
  }
  function textAt(s: Session, path: string[]) {
    const [kind, id, field, subfield] = path
    if (!id || !field) return fail('entityNotFound', s.id, id ?? null, 'Text source not found')
    if (kind === 'item') {
      const row = item(s, id)
      if (field === 'text') return row.text
      if (field === 'title' && row.work) return row.work.title
      if (field === 'output' && row.work) return row.work.output
    } else if (kind === 'turn') {
      const row = turn(s, id)
      if (field === 'provider') return row.modelSelection.provider
      if (field === 'model') return row.modelSelection.model
      if (field === 'effort' && row.modelSelection.effort !== null) return row.modelSelection.effort
      if (field === 'runtime') return row.runtimeMode
      if (field === 'error' && row.error !== null) return row.error
    } else if (kind === 'request') {
      const r = request(s, id)
      if (field === 'title') return r.title
      if (field === 'subject') return r.subject
      if (field === 'selected') {
        const selected = r.options.find((option) => option.id === r.selectedOption)
        if (selected) return selected.label
      }
    } else if (kind === 'question' && subfield) {
      const { row, answer } = question(s, id, field)
      if (subfield === 'header' && row.header !== undefined) return row.header
      if (subfield === 'prompt') return row.prompt
      if (subfield === 'freeText' && answer) return answer.text
    } else if (kind === 'selection' && subfield && path[4]) {
      const { row, answer } = question(s, id, field)
      const option = row.options.find((entry) => entry.id === subfield && answer?.optionIds.includes(entry.id))
      if (option && path[4] === 'label') return option.label
    } else if (kind === 'change' && subfield) {
      const row = change(s, id, field)
      if (subfield === 'path') return row.path
      if (subfield === 'change') return row.change
      if (subfield === 'diff') return row.diff
    }
    return fail('entityNotFound', s.id, id, 'Text source not found')
  }
  function pendingQuestion(q: MockQuestion): ApprovalRequest {
    return {
      id: q.id,
      turnId: q.turnId,
      providerReference: '',
      itemId: null,
      title: q.questions[0]?.prompt ?? 'Question from the agent',
      subject: '',
      isCommand: false,
      reason: '',
      scope: '',
      details: '',
      options: [],
      status: q.status,
      selectedOption: null,
      responseSubmitted: q.submitting,
      uncertain: q.uncertain,
      question: {
        questions: structuredClone(q.questions),
        answers: q.submitting || q.answers.length ? structuredClone(q.answers) : null
      }
    }
  }
  return {
    project: {
      turn(sessionId, turnId) {
        const s = session(sessionId)
        return overview(s, turn(s, turnId))
      },
      item(sessionId, itemId) {
        const s = session(sessionId)
        return historyItem(s, item(s, itemId))
      },
      request(sessionId, requestId) {
        const s = session(sessionId),
          r = request(s, requestId)
        const position = allRequests(s, r.turnId).findIndex((entry) => entry.id === requestId)
        return { history: historyRequest(s, r, position), request: r.status === 'pending' ? structuredClone(r) : null }
      }
    },
    async control(id) {
      const s = session(id),
        snapshot = world.snapshot()
      const latest = [...s.turns].sort((a, b) => a.position - b.position).at(-1)
      return {
        epoch: snapshot.epoch,
        sequence: snapshot.sequence,
        sessionId: id,
        summary: structuredClone(world.summary(s)),
        latestTurn: latest ? overview(s, latest) : null,
        runtimePresent: latest?.status === 'working' || latest?.status === 'stopping',
        pendingRequests: structuredClone([
          ...s.requests.filter((r) => r.status === 'pending'),
          ...questions(s)
            .filter((q) => q.status === 'pending')
            .map(pendingQuestion)
        ])
      }
    },
    async turns(id, window) {
      const s = session(id)
      return page(
        s,
        null,
        'turns',
        s.turns.map((row) => overview(s, row)),
        window
      )
    },
    async items(id, turnId, collection, window) {
      const s = session(id)
      turn(s, turnId)
      return page(
        s,
        turnId,
        `items:${turnId}:${collection}`,
        s.items
          .filter(
            (row) =>
              row.turnId === turnId &&
              (collection === 'all' || row.kind === (collection === 'plans' ? 'plan' : 'notice'))
          )
          .map((row) => historyItem(s, row)),
        window
      )
    },
    async requests(id, turnId, window) {
      const s = session(id)
      turn(s, turnId)
      return page(
        s,
        turnId,
        `requests:${turnId}`,
        allRequests(s, turnId).map((row, index) => historyRequest(s, row, index)),
        window
      )
    },
    async questions(id, requestId, window) {
      const s = session(id),
        r = request(s, requestId),
        q = r.question
      if (!q) return fail('entityNotFound', id, requestId, 'Question request not found')
      const visible = r.status === 'resolved' || !!q.answers?.length
      const rows: HistoryQuestionAnswer[] = (visible ? q.questions : []).map((row, position) => {
        const answer = q.answers?.find((a) => a.questionId === row.id)
        return {
          id: row.id,
          position,
          header: row.header === undefined ? null : value(s, ['question', requestId, row.id, 'header'], row.header),
          prompt: value(s, ['question', requestId, row.id, 'prompt'], row.prompt),
          freeText: answer ? value(s, ['question', requestId, row.id, 'freeText'], answer.text) : null,
          skipped: !answer || (!answer.optionIds.length && !answer.text),
          selectionCount: answer?.optionIds.length ?? 0
        }
      })
      return page(s, requestId, `questions:${requestId}`, rows, window)
    },
    async selections(id, requestId, questionId, window) {
      const s = session(id),
        { row, answer } = question(s, requestId, questionId)
      const rows: HistoryQuestionSelection[] = (answer?.optionIds ?? []).map((optionId, position) => {
        const option = row.options.find((entry) => entry.id === optionId)
        if (!option) return fail('entityNotFound', id, optionId, 'Selected option not found')
        return {
          id: optionId,
          position,
          label: value(s, ['selection', requestId, questionId, optionId, 'label'], option.label)
        }
      })
      return page(s, questionId, `selections:${requestId}:${questionId}`, rows, window)
    },
    async changes(id, itemId, window) {
      const s = session(id),
        work = item(s, itemId).work
      if (!work) return fail('entityNotFound', id, itemId, 'Item has no work')
      const listRevision = revision(JSON.stringify(work.changes))
      const rows: HistoryFileChange[] = work.changes.map((row, position) => {
        const changeId = token({ index: position, revision: listRevision })
        return {
          id: changeId,
          position,
          path: value(s, ['change', itemId, changeId, 'path'], row.path),
          change: value(s, ['change', itemId, changeId, 'change'], row.change),
          diff: value(s, ['change', itemId, changeId, 'diff'], row.diff)
        }
      })
      return page(s, itemId, `changes:${itemId}`, rows, window, listRevision)
    },
    async text(id, ref: HistoryTextRef, window: HistoryTextWindow) {
      const s = session(id),
        snapshot = world.snapshot()
      let key: TextKey
      try {
        key = untoken(ref.id) as TextKey
      } catch {
        return fail('entityNotFound', id, null, 'Invalid text reference')
      }
      if (!key || typeof key.epoch !== 'string') fail('entityNotFound', id, null, 'Invalid text reference')
      if (key.epoch !== snapshot.epoch) fail('expiredCursor', id, null, 'Text reference expired')
      if (key.session !== id || !Array.isArray(key.path) || !key.path.every((v) => typeof v === 'string'))
        fail('entityNotFound', id, null, 'Text reference has a different scope')
      const source = textAt(s, key.path)
      if (revision(source) !== ref.revision) fail('staleContent', id, null, 'Text changed')
      const data = encoder.encode(source),
        max = 64 * 1024
      let start = 0,
        end = data.length
      if (window.kind === 'around') {
        if (!/^(0|[1-9]\d*)$/.test(window.byteOffset) || BigInt(window.byteOffset) > BigInt(data.length))
          fail('invalidCursor', id, null, 'Invalid byte offset')
        start = Number(window.byteOffset)
      } else if (window.kind === 'before' || window.kind === 'after') {
        let cursor: { epoch: string; session: string; ref: HistoryTextRef; offset: number }
        try {
          cursor = untoken(window.cursor) as typeof cursor
        } catch {
          return fail('invalidCursor', id, null, 'Invalid text cursor')
        }
        if (!cursor || typeof cursor.epoch !== 'string') fail('invalidCursor', id, null, 'Invalid text cursor')
        if (cursor.epoch !== snapshot.epoch) fail('expiredCursor', id, null, 'Text cursor expired')
        if (
          cursor.session !== id ||
          cursor.ref?.id !== ref.id ||
          cursor.ref?.revision !== ref.revision ||
          !Number.isInteger(cursor.offset) ||
          cursor.offset < 0 ||
          cursor.offset > data.length
        )
          fail('invalidCursor', id, null, 'Text cursor has a different scope')
        if (window.kind === 'before') end = cursor.offset
        else start = cursor.offset
      }
      if (window.kind === 'tail' || window.kind === 'before') start = Math.max(0, end - max)
      while (start > 0 && start < data.length && (data[start]! & 0xc0) === 0x80) start--
      if (window.kind !== 'tail' && window.kind !== 'before') end = Math.min(end, start + max)
      while (end > start && end < data.length && (data[end]! & 0xc0) === 0x80) end--
      if (end - start > max) {
        start = end - max
        while (start < end && (data[start]! & 0xc0) === 0x80) start++
      }
      const cursor = (offset: number) => token({ epoch: snapshot.epoch, session: id, ref, offset })
      return {
        epoch: snapshot.epoch,
        sequence: snapshot.sequence,
        sessionId: id,
        textRef: ref,
        startByte: String(start),
        endByte: String(end),
        totalBytes: String(data.length),
        text: decoder.decode(data.subarray(start, end)),
        beforeCursor: cursor(start),
        afterCursor: cursor(end),
        hasEarlier: start > 0,
        hasLater: end < data.length
      }
    }
  }
}
