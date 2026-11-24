import assert from 'node:assert/strict'
import { DatabaseSync } from 'node:sqlite'

// Reconstruct the full persisted projection for read-only native diagnostics.
// Requests retain their original payload in v8; Turns and Items do not.
function canonicalReader(db) {
  const textRow = db.prepare(
    'SELECT session_id,owner_id,field,revision,byte_length,preview FROM paging_texts WHERE id=?'
  )
  const parts = db.prepare(
    'SELECT position,start_byte,content FROM paging_text_parts WHERE text_id=? ORDER BY position'
  )
  const text = (session, owner, field, descriptor) => {
    if (descriptor == null) {
      assert.equal(
        db
          .prepare('SELECT count(*) AS count FROM paging_texts WHERE session_id=? AND owner_id=? AND field=?')
          .get(session, owner, field).count,
        0
      )
      return null
    }
    const row = textRow.get(descriptor.textRef.id)
    assert.ok(row, `Missing persisted text: ${owner}/${field}`)
    assert.equal(row.session_id, session)
    assert.equal(row.owner_id, owner)
    assert.equal(row.field, field)
    assert.equal(row.revision, descriptor.textRef.revision)
    assert.equal(String(row.byte_length), descriptor.byteLength)
    assert.equal(row.preview, descriptor.preview)
    let result = ''
    let bytes = 0
    for (const [index, part] of parts.all(descriptor.textRef.id).entries()) {
      assert.equal(part.position, index)
      assert.equal(part.start_byte, bytes)
      const size = Buffer.byteLength(part.content)
      assert.ok(size > 0 && size <= 65536)
      result += part.content
      bytes += size
    }
    assert.equal(bytes, row.byte_length)
    assert.ok(result.startsWith(row.preview))
    assert.equal(descriptor.complete, Buffer.byteLength(row.preview) === bytes)
    return result
  }
  const turn = (row) => {
    const h = JSON.parse(row.header)
    assert.equal(h.id, row.id)
    assert.equal(h.sessionId, row.session_id)
    assert.equal(h.position, row.position)
    assert.equal(JSON.stringify(h.status), row.status)
    const read = (field, value) => text(row.session_id, row.id, field, value)
    return {
      id: row.id,
      sessionId: row.session_id,
      position: row.position,
      status: h.status,
      workModes: h.workModes ?? null,
      startedAtMs: h.startedAtMs,
      settledAtMs: h.settledAtMs,
      modelSelection: {
        provider: read('modelProvider', h.modelProvider),
        model: read('modelId', h.modelId),
        effort: read('modelEffort', h.modelEffort)
      },
      runtimeMode: read('runtimeMode', h.runtimeMode),
      error: read('error', h.error)
    }
  }
  const item = (row) => {
    const h = JSON.parse(row.header)
    assert.equal(h.id, row.id)
    assert.equal(h.sessionId, row.session_id)
    assert.equal(h.turnId, row.turn_id)
    assert.equal(h.position, row.position)
    assert.equal(JSON.stringify(h.kind), row.kind)
    assert.equal(h.completed, Boolean(row.completed))
    const read = (owner, field, value) => text(row.session_id, owner, field, value)
    let work = null
    if (h.work) {
      const changes = db
        .prepare('SELECT * FROM paging_files WHERE session_id=? AND item_id=? ORDER BY position')
        .all(row.session_id, row.id)
        .map((file, index) => {
          const f = JSON.parse(file.header)
          assert.equal(file.position, index)
          assert.equal(f.id, file.id)
          assert.equal(f.position, file.position)
          return {
            path: read(file.id, 'path', f.path),
            change: read(file.id, 'change', f.change),
            diff: read(file.id, 'diff', f.diff)
          }
        })
      assert.equal(changes.length, h.work.changeCount)
      work = {
        title: read(row.id, 'title', h.work.title),
        status: h.work.status,
        ...(h.work.action ? { action: h.work.action } : {}),
        output: read(row.id, 'output', h.work.output),
        outputDroppedBytes: h.work.outputDroppedBytes,
        changes
      }
    } else {
      assert.equal(
        db
          .prepare('SELECT count(*) AS count FROM paging_files WHERE session_id=? AND item_id=?')
          .get(row.session_id, row.id).count,
        0
      )
    }
    return {
      id: row.id,
      sessionId: row.session_id,
      turnId: row.turn_id,
      position: row.position,
      kind: h.kind,
      completed: h.completed,
      createdAtMs: h.createdAtMs,
      text: read(row.id, 'text', h.text),
      providerReference: row.provider_reference,
      work
    }
  }
  return { turn, item }
}

export function inspectHistoryStore(path) {
  const db = new DatabaseSync(path, { readOnly: true })
  try {
    // The real app may be committing while diagnostics read its disposable store.
    db.exec('PRAGMA busy_timeout=5000')
    const schema = db.prepare('PRAGMA user_version').get().user_version
    const canonical = schema >= 8 ? canonicalReader(db) : null
    const sessions = db
      .prepare("SELECT id,payload FROM sessions ORDER BY json_extract(payload,'$.createdAtMs') DESC,rowid DESC")
      .all()
      .map((row) => ({
        ...JSON.parse(row.payload),
        turns: canonical
          ? db
              .prepare('SELECT * FROM paging_turns WHERE session_id=? ORDER BY position')
              .all(row.id)
              .map(canonical.turn)
          : db
              .prepare('SELECT payload FROM turns WHERE session_id=? ORDER BY position')
              .all(row.id)
              // Turns saved before work modes existed have none, as the v8 reader reports.
              .map((r) => ({ workModes: null, ...JSON.parse(r.payload) })),
        items: canonical
          ? db
              .prepare('SELECT * FROM paging_items WHERE session_id=? ORDER BY position')
              .all(row.id)
              .map(canonical.item)
          : db
              .prepare('SELECT payload FROM items WHERE session_id=? ORDER BY position')
              .all(row.id)
              .map((r) => JSON.parse(r.payload)),
        requests: db
          .prepare('SELECT payload FROM requests WHERE session_id=? ORDER BY rowid')
          .all(row.id)
          .map((r) => JSON.parse(r.payload))
      }))
    return {
      history: { sequence: db.prepare('SELECT sequence FROM metadata').get().sequence, sessions },
      receipts: db.prepare('SELECT * FROM receipts ORDER BY rowid').all(),
      schema,
      journal: db.prepare('PRAGMA journal_mode').get()
    }
  } finally {
    db.close()
  }
}
