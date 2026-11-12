import { execFileSync, spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync, mkdirSync, cpSync, existsSync } from 'node:fs'
import { resolve, join, dirname } from 'node:path'
import { createHash } from 'node:crypto'

const baseline = resolve(process.argv[2] ?? '/tmp/sphyrna-baseline-20261111T223138')
const output = resolve('artifacts/review/walking-skeleton')
const manifest = JSON.parse(readFileSync(join(baseline, 'manifest.json'), 'utf8'))
const before = new Map(manifest.files.map((file) => [file.path, file]))
const paths = execFileSync('git', ['ls-files', '--cached', '--others', '--exclude-standard', '-z'], {
  encoding: 'utf8'
})
  .split('\0')
  .filter(Boolean)
const current = new Map(
  paths
    .filter(existsSync)
    .map((path) => [path, { path, sha256: createHash('sha256').update(readFileSync(path)).digest('hex') }])
)
const changed = [...new Set([...before.keys(), ...current.keys()])]
  .sort()
  .filter((path) => before.get(path)?.sha256 !== current.get(path)?.sha256)
  .map((path) => ({
    path,
    status: !before.has(path) ? 'added' : !current.has(path) ? 'deleted' : 'modified',
    before: before.get(path)?.sha256 ?? null,
    after: current.get(path)?.sha256 ?? null
  }))
mkdirSync(output, { recursive: true })
cpSync(baseline, join(output, 'baseline'), { recursive: true })
let patch = ''
for (const file of changed) {
  const oldPath = before.has(file.path) ? join(baseline, 'files', file.path) : '/dev/null'
  const newPath = current.has(file.path) ? resolve(file.path) : '/dev/null'
  const diff = spawnSync('diff', ['-u', '-L', `before/${file.path}`, '-L', `after/${file.path}`, oldPath, newPath], {
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024
  })
  if (diff.status !== 0 && diff.status !== 1) throw new Error(diff.stderr)
  patch += diff.stdout
  if (current.has(file.path)) {
    const destination = join(output, 'after', file.path)
    mkdirSync(dirname(destination), { recursive: true })
    cpSync(newPath, destination)
  }
}
writeFileSync(
  join(output, 'changes.json'),
  JSON.stringify(
    { baseline, sourceRoot: process.cwd(), baselineFiles: before.size, currentFiles: current.size, files: changed },
    null,
    2
  )
)
writeFileSync(join(output, 'changes.patch'), patch)
console.log(
  JSON.stringify({
    output,
    changed: changed.length,
    added: changed.filter((f) => f.status === 'added').length,
    modified: changed.filter((f) => f.status === 'modified').length,
    deleted: changed.filter((f) => f.status === 'deleted').length
  })
)
