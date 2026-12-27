// makepkg consumes only the checked local payload. No downloads, dependency
// installs, signing or publication. The verification record stays on the host.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFile, lstat, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { basename, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { fileSha256 } from './process-staging.mjs'
import { parseReleaseVersion } from './release-version.mjs'
import { sourceIdentity, sourceChanged } from './source-identity.mjs'

const bundle = resolve('target/release/bundle/arch')
const archive = 'bytebite-code.tar'
const manifest = join(bundle, 'payload.json')
const desktop = 'ByteBite Code.desktop'
const icon = 'bytebite-code.png'
const paths = [
  'usr/bin/bytebite-code',
  'usr/bin/bytebite-code-launcher',
  `usr/share/applications/${desktop}`,
  `usr/share/icons/hicolor/256x256/apps/${icon}`,
  'usr/share/licenses/bytebite-code/LICENSE',
  'usr/share/licenses/bytebite-code/THIRD_PARTY_NOTICES.md'
]

// libalpm orders a directly attached alphabetic suffix before the final
// version. A separator before "beta" would reverse that comparison.
export function archVersion(version) {
  const { base, beta, text } = parseReleaseVersion(version)
  if (version !== text) throw new Error('Expected a canonical release version.')
  return beta === null ? base : `${base}beta${beta}`
}

function packageName(version) {
  return `bytebite-code-${archVersion(version)}-1-x86_64.pkg.tar.zst`
}

export async function prepareArch({ source, triple, version, debian, prepareOnly, env }) {
  const pkgver = archVersion(version)
  await mkdir(bundle, { recursive: true })
  const stage = await mkdtemp(join(bundle, '.stage-'))
  try {
    const payload = join(stage, 'payload')
    await mkdir(payload)
    const inputs = {
      'bytebite-code': 'target/release/bytebite-code',
      'bytebite-code-launcher': 'target/release/bytebite-code-launcher',
      [desktop]: join('packaging/arch', desktop),
      [icon]: 'apps/desktop/src-tauri/icons/icon.png',
      LICENSE: 'LICENSE',
      'THIRD_PARTY_NOTICES.md': 'THIRD_PARTY_NOTICES.md'
    }
    const files = {}
    for (const path of paths) {
      const name = basename(path)
      const input = debian
        ? join(debian.root, path.replace('share/licenses/bytebite-code', 'lib/ByteBite Code'))
        : inputs[name]
      if (!(await lstat(input)).isFile()) throw new Error(`Missing regular file: ${input}`)
      const target = join(payload, name)
      await copyFile(input, target)
      files[path] = await fileSha256(target)
      if (debian && !path.startsWith('usr/bin/') && files[path] !== (await fileSha256(inputs[name])))
        throw new Error(`Unexpected Debian resource: ${name}`)
    }
    // Recreate the tar even if the package version hasn't changed.
    const tar = join(bundle, archive)
    execFileSync('tar', ['-cf', tar, '-C', payload, ...paths.map((path) => basename(path))])
    const sha256 = await fileSha256(tar)
    const template = await readFile('packaging/arch/PKGBUILD', 'utf8')
    await writeFile(join(bundle, 'PKGBUILD'), template.replace('@VERSION@', pkgver).replace('@SHA256@', sha256))
    if (sourceChanged(source, sourceIdentity())) throw new Error('Source changed during packaging.')
    await writeFile(
      manifest,
      JSON.stringify({ source, triple, version, files, sha256, debianSha256: debian?.sha256 }, null, 2)
    )
    // A failed or skipped build must never pick up a previous package.
    await rm(join(bundle, packageName(version)), { force: true })
    if (prepareOnly) {
      console.log(`Prepared ${bundle}/PKGBUILD and ${archive}\nSHA-256 ${sha256}`)
      return
    }
    // Keep makepkg's cleanup and output inside this run's staging area.
    for (const name of ['PKGBUILD', archive]) await copyFile(join(bundle, name), join(stage, name))
    execFileSync('makepkg', ['--nodeps', '--cleanbuild', '--nosign'], {
      cwd: stage,
      stdio: 'inherit',
      env: { ...env, PKGDEST: stage, SRCDEST: stage, BUILDDIR: stage, PKGEXT: '.pkg.tar.zst' }
    })
    await copyFile(join(stage, packageName(version)), join(bundle, packageName(version)))
    return await verifyArch()
  } finally {
    await rm(stage, { recursive: true, force: true })
  }
}

export function checkArchMetadata(metadata, version) {
  const lines = metadata.split('\n')
  for (const [field, expected] of Object.entries({
    pkgname: 'bytebite-code',
    pkgver: `${archVersion(version)}-1`,
    arch: 'x86_64'
  })) {
    const values = lines.filter((line) => line.startsWith(`${field} = `))
    if (values.length !== 1 || values[0] !== `${field} = ${expected}`) throw new Error(`Unexpected ${field}.`)
  }
}

async function verifyArch() {
  const record = JSON.parse(await readFile(manifest, 'utf8'))
  const { source, version, files } = record
  if (sourceChanged(source, sourceIdentity())) throw new Error('Source changed since Arch package preparation.')
  if (record.sha256 !== (await fileSha256(join(bundle, archive)))) throw new Error('The staged archive changed.')
  const { base, beta } = parseReleaseVersion(version)
  const preview = archVersion(`${base}-beta.${beta ?? 1}`)
  if (Number(execFileSync('vercmp', [`${preview}-1`, `${base}-1`])) !== -1)
    throw new Error('The Arch preview must precede the stable package.')
  const file = join(bundle, packageName(version))
  const sha256 = await fileSha256(file)
  // Inspect the returned archive without installing or running its contents.
  const tar = (...args) => execFileSync('tar', ['--zstd', ...args], { maxBuffer: 256 * 1024 * 1024 })
  const entries = tar('-tf', file).toString().trimEnd().split('\n')
  const details = tar('--numeric-owner', '-tvf', file).toString().trimEnd().split('\n')
  const expected = new Set([...paths, '.PKGINFO', '.BUILDINFO', '.MTREE'])
  for (const [index, name] of entries.entries()) {
    const directory = name.endsWith('/') && paths.some((path) => path.startsWith(name))
    const mode = directory ? 'drwxr-xr-x' : name.startsWith('usr/bin/') ? '-rwxr-xr-x' : '-rw-r--r--'
    if ((!directory && !expected.delete(name)) || !details[index]?.startsWith(`${mode} 0/0`))
      throw new Error(`Unexpected Arch package entry or permissions: ${name}`)
  }
  if (expected.size) throw new Error(`Missing Arch entries: ${[...expected]}`)
  checkArchMetadata(tar('-xOf', file, '.PKGINFO').toString(), version)
  for (const path of paths) {
    const digest = createHash('sha256')
      .update(tar('-xOf', file, path))
      .digest('hex')
    if (digest !== files[path]) throw new Error(`Arch package changed ${path}.`)
  }
  if ((await fileSha256(file)) !== sha256 || sourceChanged(source, sourceIdentity()))
    throw new Error('The package or source changed during verification.')
  const folder = resolve('artifacts/package', new Date().toISOString().replaceAll(':', '-'))
  await mkdir(folder, { recursive: true })
  await writeFile(join(bundle, 'SHA256SUMS'), `${sha256}  ${basename(file)}\n`)
  await writeFile(
    join(folder, 'package.json'),
    JSON.stringify({ ...record, payloadSha256: record.sha256, file, sha256 }, null, 2)
  )
  console.log(`Verified ${file}\nSHA-256 ${sha256}`)
  return file
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  if (process.argv.length !== 3 || process.argv[2] !== '--verify')
    throw new Error('Use --verify with the prepared package.')
  await verifyArch()
}
