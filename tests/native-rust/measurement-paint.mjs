// This function is serialized into the measured page. The host only arms
// the round and collects the rows. Its polling clock never enters a row.
export function armRenderRound(round, prompt, prefix, callbackMs) {
  window.__pairedRender ??= { rows: [] }
  const probe = window.__pairedRender
  probe.listeners?.abort()
  probe.listeners = new AbortController()
  const listen = (type, callback) =>
    window.addEventListener(type, callback, { capture: true, signal: probe.listeners.signal })
  const single = (selector, root = document) => {
    const nodes = root.querySelectorAll(selector)
    return nodes.length === 1 ? nodes[0] : null
  }
  const editor = () => single('textarea[aria-label="Message"]')
  const turn = () => single('[data-turn-status]')
  const foreground = () => !document.hidden && document.hasFocus() && !window.__measureFocusLost
  const visible = (node, rect = node.getBoundingClientRect()) => {
    if (
      !rect.width ||
      !rect.height ||
      rect.top < 0 ||
      rect.left < 0 ||
      rect.bottom > innerHeight ||
      rect.right > innerWidth
    )
      return false
    if (node.closest('[inert], [aria-hidden="true"], [data-pane-active="false"]')) return false
    for (let parent = node; parent; parent = parent.parentElement) {
      const style = getComputedStyle(parent)
      if (style.visibility !== 'visible' || Number(style.opacity) === 0) return false
    }
    return node.contains(document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2))
  }
  // Check the actual text range, not the bounding box of a long reply.
  const shows = (node, text) => {
    if (!node?.textContent.trimStart().startsWith(text)) return false
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT)
    let first = walker.nextNode()
    while (first && !first.data.trim()) first = walker.nextNode()
    const start = first?.data.indexOf(text) ?? -1
    if (start < 0) return false
    const range = document.createRange()
    range.setStart(first, start)
    range.setEnd(first, start + text.length)
    return visible(first.parentElement, range.getBoundingClientRect())
  }
  const seen = {}
  let typed = false
  let clicked = false
  const stopButton = 'button[aria-label="Stop the agent"]'
  const reply = '[data-slot="assistant-message"] [data-slot="chat-markdown"]'
  function resultVisible(kind, current) {
    const message = single('[data-slot="user-message"] [data-slot="chat-markdown"]', current)
    if (message?.textContent.trim() !== prompt) return false
    const { turnStatus } = current.dataset
    if (kind === 'stop') {
      return clicked && turnStatus === 'interrupted' && shows(single('[data-slot="turn-line"]', current), 'Interrupted')
    }
    if (turnStatus !== 'working') return false
    if (kind === 'send') return shows(single(reply, current), prefix)
    const input = editor()
    return typed && input?.value === 'x' && document.activeElement === input && visible(input)
  }
  const start = (kind, inputMs, valid) => {
    if (seen[kind]) {
      seen[kind].error = 'duplicate input'
      return
    }
    const row = { round, kind, inputMs }
    seen[kind] = row
    probe.rows.push(row)
    const initial = turn()
    const ready =
      kind === 'send'
        ? !document.querySelector('[data-turn-status]')
        : initial?.dataset.turnStatus === 'working' &&
          initial.dataset.sessionId &&
          initial.dataset.turnId &&
          single(reply, initial)?.textContent.trimStart().startsWith(prefix)
    if (!foreground() || !valid || !ready) {
      row.error = 'unexpected input target, state or focus'
      return
    }
    if (initial) Object.assign(row, { sessionId: initial.dataset.sessionId, turnId: initial.dataset.turnId })
    if (kind === 'key' && callbackMs === 3000) {
      row.callbacks = []
      const tick = () => {
        const now = performance.now()
        if (
          seen.stop ||
          !foreground() ||
          !initial.isConnected ||
          initial.dataset.turnStatus !== 'working' ||
          initial.dataset.sessionId !== row.sessionId ||
          initial.dataset.turnId !== row.turnId ||
          row.callbacks.length >= 2048
        ) {
          row.callbackError = 'stream window lost or interrupted'
          return
        }
        row.callbacks.push(now)
        if (now - inputMs < callbackMs) requestAnimationFrame(tick)
      }
      requestAnimationFrame(tick)
    }
    let matched = false
    const frame = () => {
      const now = performance.now()
      if (row.error) return
      if (!foreground() || now - inputMs > 5000) {
        row.error = 'focus lost or render observation expired'
        return
      }
      const current = turn()
      if (document.querySelectorAll('[data-turn-status]').length > 1) {
        row.error = 'ambiguous Turn'
        return
      }
      if (current) {
        const { sessionId, turnId } = current.dataset
        if (!sessionId || !turnId || (row.sessionId && (sessionId !== row.sessionId || turnId !== row.turnId))) {
          row.error = 'missing or changed Turn identity'
          return
        }
        Object.assign(row, { sessionId, turnId })
        const ready = resultVisible(kind, current)
        if (ready && matched) {
          row.renderMs = now
          return
        }
        if (ready) {
          matched = true
          if (callbackMs) row.witnessMs = performance.now()
        } else if (matched) row.error = 'visible result changed before next frame'
      } else if (row.sessionId) row.error = 'Turn disappeared'
      if (!row.error) requestAnimationFrame(frame)
    }
    requestAnimationFrame(frame)
  }
  listen('keydown', (event) => {
    const at = performance.now()
    if (event.key !== 'Enter' && event.key !== 'x') return
    const input = editor()
    const send = event.key === 'Enter'
    start(
      send ? 'send' : 'key',
      at,
      input &&
        event.target === input &&
        document.activeElement === input &&
        !event.repeat &&
        !event.isComposing &&
        !event.altKey &&
        !event.ctrlKey &&
        !event.metaKey &&
        !event.shiftKey &&
        input.value === (send ? prompt : '') &&
        visible(input)
    )
  })
  listen('input', (event) => {
    if (seen.key && event.target === editor() && event.target.value === 'x') typed = true
  })
  listen('mouseup', (event) => {
    const at = performance.now()
    const button = event.target.closest?.(stopButton)
    if (button)
      start(
        'stop',
        at,
        event.button === 0 &&
          button === single(stopButton) &&
          !button.disabled &&
          editor()?.value === 'x' &&
          visible(button)
      )
  })
  listen('click', (event) => {
    if (seen.stop && event.target.closest?.(stopButton)) clicked = true
  })
}

// These are diagnostic callback latencies only. Neither clock establishes
// presentation by WindowServer. Keep them out of the paired resource scores.
export function renderObservations(record) {
  const beta = record.client === 'tauri'
  const rows = record.renderRows ?? []
  const reasons = []
  const observations = []
  const sessions = new Set()
  let lastRender = -1
  if (record.diagnostic) reasons.push('background diagnostic')
  if (record.marks.some((m) => !m.state.active_window || !m.state.visible)) reasons.push('inactive or hidden window')
  if (rows.length !== record.route.prompts.length * 3) reasons.push('unexpected number of render observations')
  for (const round of record.route.prompts.keys()) {
    const state = (name) => record.marks.find((mark) => mark.name === name && mark.round === round)?.state
    const stream = state('stream')
    const { session_id: sessionId, turn_id: turnId } = stream ?? {}
    const same = (s) => s?.session_id === sessionId && s?.turn_id === turnId && s?.visible && s.active_window
    if (
      !sessionId ||
      !turnId ||
      sessions.has(sessionId) ||
      !same(stream) ||
      !same(state('stop')) ||
      !same(state('interrupted')) ||
      stream.status !== 'working' ||
      state('stop').status !== 'working' ||
      state('interrupted').status !== 'interrupted'
    ) {
      reasons.push('round ' + round + ': missing, reused or changed Session/Turn')
    }
    if (stream?.draft_bytes !== 0 || state('stop')?.draft_bytes !== 1 || state('interrupted')?.draft_bytes !== 1) {
      reasons.push('round ' + round + ': missing or stale stream edit')
    }
    sessions.add(sessionId)
    for (const kind of ['send', 'key', 'stop']) {
      const hits = rows.filter((row) => row?.kind === kind && row.round === round)
      const label = 'round ' + round + ' ' + kind
      if (hits.length !== 1) {
        reasons.push(label + ': missing or duplicate input')
        continue
      }
      const { inputMs, renderMs, error, ...row } = hits[0]
      if (error) reasons.push(label + ': ' + error)
      else if (row.sessionId !== sessionId || row.turnId !== turnId) reasons.push(label + ': wrong Session/Turn')
      else if (
        !Number.isFinite(inputMs) ||
        !Number.isFinite(renderMs) ||
        inputMs < 0 ||
        inputMs <= lastRender ||
        renderMs <= inputMs ||
        renderMs - inputMs > 5000
      ) {
        reasons.push(label + ': invalid or expired monotonic timestamps')
      } else {
        lastRender = renderMs
        observations.push({ round, kind, elapsedMs: renderMs - inputMs })
      }
    }
  }
  return {
    clock: beta ? 'performance.now()' : 'Instant',
    endpoint: beta ? 'second animation callback with visible DOM result' : 'callback following visible GPUI paint',
    status: reasons.length ? 'excluded' : 'observed',
    reasons,
    observations: reasons.length ? [] : observations
  }
}
