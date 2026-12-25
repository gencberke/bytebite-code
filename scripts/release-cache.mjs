// Reuse locked external dependencies across releases. Local crates (including
// path patches) must be rebuilt even when the only change is the app version.
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { parse } from 'smol-toml'

export function releaseDependencies(lock, manifest) {
  const workspace = parse(manifest)
  delete workspace.workspace.package.version
  const packages = parse(lock).package
  const local = packages.filter((pkg) => !pkg.source)
  if (!local.length || !local.every((pkg) => /^[\w-]+$/.test(pkg.name))) throw new Error('Invalid local packages')
  const dependencies = packages.map((pkg) => (pkg.source ? pkg : { ...pkg, version: null }))
  return {
    digest: createHash('sha256')
      .update(JSON.stringify([workspace, dependencies]))
      .digest('hex'),
    local: [...new Set(local.map((pkg) => pkg.name))]
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { digest, local } = releaseDependencies(readFileSync('Cargo.lock', 'utf8'), readFileSync('Cargo.toml', 'utf8'))
  console.log('digest=' + digest)
  console.log('local=' + local.join(' '))
}
