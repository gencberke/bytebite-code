import { execFile } from 'node:child_process'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'

const run = promisify(execFile)

/** Measure the device and, when supplied, the two processes belonging to this window. */
export async function macCounters(workspace) {
  const sampler = join(workspace, 'macos-counters')
  await run('xcrun', [
    'clang',
    '-fobjc-arc',
    '-framework',
    'CoreGraphics',
    '-framework',
    'Foundation',
    '-framework',
    'IOKit',
    fileURLToPath(new URL('./measurement-macos.m', import.meta.url)),
    '-o',
    sampler
  ])
  return async ({ host = 0, webContent = 0 } = {}) =>
    JSON.parse((await run(sampler, [String(host), String(webContent)])).stdout)
}
