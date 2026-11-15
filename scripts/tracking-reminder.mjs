#!/usr/bin/env node
// Project hook for Claude Code and Codex (see docs/workflows/tracking.md).
// SessionStart records the repo state. Stop asks the agent, once per changed
// state, to bring the Linear issue and the owning documents up to date.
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
  const git = (...args) => execFileSync('git', ['-C', root, ...args], { encoding: 'utf8' })
  return createHash('sha256').update(git('rev-parse', 'HEAD')).update(git('status', '--porcelain')).digest('hex')
}

const input = readInput()
const event = input.hook_event_name
const session = String(input.session_id ?? 'unknown').replace(/[^A-Za-z0-9_.-]/g, '_')
const markerDir = path.join(tmpdir(), 'sphyrna-tracking')
const marker = path.join(markerDir, session)

let state
try {
  state = repoState()
} catch {
  // Not a usable checkout: never get in the agent's way.
  if (event === 'Stop') console.log('{}')
  process.exit(0)
}

const remember = () => {
  mkdirSync(markerDir, { recursive: true })
  writeFileSync(marker, state)
}

if (event === 'SessionStart') {
  remember()
  process.exit(0)
}

if (event !== 'Stop') process.exit(0)

let previous = null
try {
  previous = readFileSync(marker, 'utf8')
} catch {
  // No baseline for this session yet.
}

// Stay quiet when already continued by this hook, when there is no baseline,
// or when nothing changed since the last reminder.
if (input.stop_hook_active || previous === null || previous === state) {
  // Also absorb edits made while answering the reminder itself.
  if (previous === null || input.stop_hook_active) remember()
  console.log('{}')
  process.exit(0)
}

remember()
console.log(
  JSON.stringify({
    decision: 'block',
    reason: [
      'Tracking check (project hook): files or commits in this repo changed since the last check.',
      'Before you stop:',
      '1. If the work belongs to a Linear issue, make it true now: the Current summary or Result, the Docs: line and a Trail line with your model, harness and conversation id (docs/workflows/tracking.md). If you found new work, file it.',
      '2. Update the repo document that owns any fact you changed (docs/workflows/documentation.md, "Which document to update").',
      'If neither applies (for example the change is unfinished and the user is still directing it, or no issue exists and none is needed), say so in one line.',
      'Do not start other work because of this message.'
    ].join('\n')
  })
)
