#!/usr/bin/env node
// Project hook for Claude Code and Codex (see docs/workflows/tracking.md).
// SessionStart records the repo state. Stop asks the agent to bring the Linear
// issue and the owning documents up to date after a new commit, or after
// uncommitted changes have waited a few turns.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')

function readInput() {
  try {
    return JSON.parse(readFileSync(0, 'utf8') || '{}')
  } catch {
    return {}
  }
}

function repoState() {
  const git = (...args) => execFileSync('git', ['-C', root, ...args], { encoding: 'utf8' }).trim()
  const head = git('rev-parse', 'HEAD')
  const tree = createHash('sha256').update(head).update(git('status', '--porcelain')).digest('hex')
  return { head, tree }
}

// Uncommitted changes wait this many turns before a reminder; a new commit
// reminds at once. SPHYRNA_TRACKING_EVERY overrides it (1 = every turn).
const configured = Number.parseInt(process.env.SPHYRNA_TRACKING_EVERY ?? '', 10)
const every = Number.isInteger(configured) && configured > 0 ? configured : 3

const input = readInput()
const event = input.hook_event_name
const session = String(input.session_id ?? 'unknown').replace(/[^A-Za-z0-9_.-]/g, '_')
const markerDir = path.join(tmpdir(), 'sphyrna-tracking')
const marker = path.join(markerDir, session)

let current
try {
  current = repoState()
} catch {
  // Not a usable checkout: never get in the agent's way.
  if (event === 'Stop') console.log('{}')
  process.exit(0)
}

// The marker holds the state of the last check and how many turns have ended
// with changes still waiting since then.
const remember = (pendingTurns = 0) => {
  mkdirSync(markerDir, { recursive: true })
  writeFileSync(marker, JSON.stringify({ ...current, pendingTurns }))
}

if (event === 'SessionStart') {
  remember()
  process.exit(0)
}

if (event !== 'Stop') process.exit(0)

let previous = null
try {
  const saved = JSON.parse(readFileSync(marker, 'utf8'))
  if (typeof saved.head === 'string' && typeof saved.tree === 'string') previous = saved
} catch {
  // No baseline for this session yet, or one from an older version of this hook.
}

const quiet = () => {
  console.log('{}')
  process.exit(0)
}

// No baseline, or the agent is answering this hook's reminder: take the
// current state as the new baseline, absorbing edits made for the reminder.
if (previous === null || input.stop_hook_active) {
  remember()
  quiet()
}

if (previous.tree === current.tree) {
  remember()
  quiet()
}

const committed = previous.head !== current.head
const pendingTurns = (Number.isInteger(previous.pendingTurns) ? previous.pendingTurns : 0) + 1

if (!committed && pendingTurns < every) {
  // Keep the old baseline so the changes stay visible at the next check.
  mkdirSync(markerDir, { recursive: true })
  writeFileSync(marker, JSON.stringify({ head: previous.head, tree: previous.tree, pendingTurns }))
  quiet()
}

remember()
console.log(
  JSON.stringify({
    decision: 'block',
    reason: [
      committed
        ? 'Tracking check (project hook): a new commit landed in this repo since the last check.'
        : `Tracking check (project hook): files in this repo have stayed changed for ${pendingTurns} turn${pendingTurns === 1 ? '' : 's'} since the last check.`,
      'Before you stop:',
      '1. If the work belongs to a Linear issue, make it true now: the Current summary or Result, the Docs: line and a Trail line with your model, harness and conversation id (docs/workflows/tracking.md). If you found new work, file it.',
      '2. Update the repo document that owns any fact you changed (docs/workflows/documentation.md, "Which document to update").',
      'If neither applies (for example the change is unfinished and the user is still directing it, the changes belong to another session, or no issue exists and none is needed), say so in one line.',
      'Do not start other work because of this message.'
    ].join('\n')
  })
)
