/**
 * Kills a test process that runs away (GEN-266). Loaded with `--import` by every test command;
 * the Node test runner forwards it to each test file's own process.
 *
 * A render or update loop can grow a test process past 2 GB of resident memory while the heap
 * cap (`--max-old-space-size`) is not yet reached, and a synchronous loop blocks the event loop,
 * so `--test-timeout` never fires. The watch therefore runs on its own worker thread, reads the
 * whole process's resident memory and ends the process with SIGKILL when it passes the ceiling,
 * or, for one test file's process, when it outlives its time limit.
 *
 * BYTEBITE_CODE_TEST_RSS_LIMIT_MB (default 1536) and BYTEBITE_CODE_TEST_FILE_LIMIT_S (default 180) change
 * the limits; 0 turns a limit off.
 */
import { Worker } from 'node:worker_threads'
import './dom-assertions.mjs'

const limit = (name, fallback) => {
  const value = Number(process.env[name] ?? fallback)
  return Number.isFinite(value) && value > 0 ? value : 0
}

// The runner's own process lasts as long as the whole run; only a test file's process is timed.
const testFile = process.env.NODE_TEST_CONTEXT?.startsWith('child') ?? false

const watch = `
const { workerData } = require('node:worker_threads')
const { writeSync } = require('node:fs')
const { rssBytes, wallMs, label } = workerData
const started = Date.now()
setInterval(() => {
  const rss = process.memoryUsage.rss()
  const elapsed = Date.now() - started
  let reason
  if (rssBytes && rss > rssBytes) reason = 'resident memory ' + Math.round(rss / 1048576) + ' MB passed ' + Math.round(rssBytes / 1048576) + ' MB'
  else if (wallMs && elapsed > wallMs) reason = 'it ran ' + Math.round(elapsed / 1000) + ' s, past ' + Math.round(wallMs / 1000) + ' s'
  if (!reason) return
  writeSync(2, '\\n[runaway-guard] Killed ' + label + ' (pid ' + process.pid + '): ' + reason + '.\\n' +
    '[runaway-guard] This is a loop or leak in the code under test. Find it by reading the code; do not rerun the same test to see if it passes.\\n')
  process.kill(process.pid, 'SIGKILL')
}, 250)
`

const rssMb = limit('BYTEBITE_CODE_TEST_RSS_LIMIT_MB', 1536)
const fileSeconds = testFile ? limit('BYTEBITE_CODE_TEST_FILE_LIMIT_S', 180) : 0
if (rssMb || fileSeconds) {
  const worker = new Worker(watch, {
    eval: true,
    // The watch needs no loader or flags of the test process.
    execArgv: [],
    env: {},
    workerData: {
      rssBytes: rssMb * 1048576,
      wallMs: fileSeconds * 1000,
      label: testFile ? `test file ${process.argv.at(-1)}` : 'test runner'
    }
  })
  worker.unref()
}
