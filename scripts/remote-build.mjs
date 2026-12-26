// Build the private gateway once for the server. Desktop users only need
// the desktop package. The browser target has a separate, locked toolchain.
import { readFile, readdir, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { brotliCompressSync, constants, gzipSync } from 'node:zlib'
import { runTool, toolEnvironment } from './toolchain.mjs'

function run(name, args, env = toolEnvironment()) {
  const result = runTool(name, args, { stdio: 'inherit', env })
  if (result.error) throw result.error
  if (result.status !== 0) process.exit(result.status ?? 1)
}

const target = 'wasm32-unknown-unknown'
const browser = resolve('apps/remote')
const wasmTarget = resolve(process.env.BYTEBITE_WASM_TARGET_DIR ?? 'target/remote-browser')
const env = toolEnvironment({ CARGO_TARGET_DIR: wasmTarget })
// Do not feed host libc headers to the freestanding WASM compilation.
delete env.C_INCLUDE_PATH
delete env.CPLUS_INCLUDE_PATH
run(
  'cargo',
  ['build', '--locked', '--manifest-path', join(browser, 'transport', 'Cargo.toml'), '--target', target, '--release'],
  env
)
run('wasm-bindgen', [
  '--target',
  'web',
  join(wasmTarget, target, 'release', 'bytebite_remote_browser.wasm'),
  '--out-dir',
  join(browser, 'src', 'bridge'),
  '--out-name',
  'protocol'
])
run('pnpm', ['--dir', 'apps/remote', 'build'])
const dist = join(browser, 'dist')
for (const path of await readdir(dist, { recursive: true })) {
  if (!/\.(?:css|js|wasm)$/.test(path)) continue
  const file = join(dist, path)
  const bytes = await readFile(file)
  if (bytes.length < 1024) continue
  await writeFile(file + '.br', brotliCompressSync(bytes, { params: { [constants.BROTLI_PARAM_QUALITY]: 8 } }))
  await writeFile(file + '.gz', gzipSync(bytes, { level: 9 }))
}
if (!process.argv.includes('--web-only'))
  run('cargo', ['build', '--release', '--locked', '-p', 'bytebite-code-directory'])
