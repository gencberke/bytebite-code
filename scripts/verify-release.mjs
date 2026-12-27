import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash, verify } from 'node:crypto'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { channelForVersion } from './release-version.mjs'
import { assetName, linuxPublicKey } from './update-package.mjs'

const repo = 'gencberke/bytebite-code'
// Public Minisign keys pinned at each platform’s first signed release.
// A different key would strand existing installations, even with a valid new signature.
const keys = {
  'x86_64-unknown-linux-gnu': linuxPublicKey,
  'aarch64-apple-darwin': 'RWTQhNqZPKhI4tkKt3jizCbyoxW6ba0/Hg62jlGpjL7b/xupEdVyCyb8',
  'x86_64-pc-windows-msvc': 'RWQiwnULZVdniMLFc2Gr9WszmrBqE9jYVc+k581xKK812ppkJYLqFXKJ'
}
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex')
const decode = (value) => Buffer.from(value, 'base64')

export function verifyUpdate(bytes, encoded, version, publicKey) {
  const key = decode(publicKey)
  const [, packet, comment, globalSignature] = decode(encoded.toString()).toString().trimEnd().split(/\r?\n/)
  const signature = decode(packet)
  assert.equal(signature.length, 74)
  assert.equal(signature.toString('ascii', 0, 2), 'ED')
  assert.ok(signature.subarray(2, 10).equals(key.subarray(2, 10)), 'Unexpected signing key')
  assert.ok(comment.startsWith('trusted comment: ') && comment.endsWith('\tversion:' + version), 'Wrong signed version')
  const verifier = { key: { kty: 'OKP', crv: 'Ed25519', x: key.subarray(10).toString('base64url') }, format: 'jwk' }
  const raw = signature.subarray(10)
  const trusted = Buffer.from(comment.slice('trusted comment: '.length))
  assert.ok(verify(null, Buffer.concat([raw, trusted]), verifier, decode(globalSignature)), 'Invalid signed comment')
  assert.ok(verify(null, createHash('blake2b512').update(bytes).digest(), verifier, raw), 'Invalid package signature')
}

export function verifyAssets(version, assets, files) {
  const expected = []
  for (const [triple, key] of Object.entries(keys)) {
    const name = assetName(triple)
    const sums = 'SHA256SUMS-' + triple
    expected.push(name, name + '.sig', sums)
    const checksums = [name, name + '.sig'].map((file) => hash(files.get(file)) + '  ' + file + '\n').join('')
    assert.equal(files.get(sums).toString(), checksums)
    verifyUpdate(files.get(name), files.get(name + '.sig'), version, key)
    console.log(name, hash(files.get(name)), 'signature and version verified')
  }
  assert.deepEqual(assets.map((a) => a.name).sort(), expected.sort())
  for (const asset of assets) assert.equal(asset.digest, 'sha256:' + hash(files.get(asset.name)))
}

async function download(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(90000) })
  if (!response.ok) throw new Error(url + ' returned ' + response.status)
  return Buffer.from(await response.arrayBuffer())
}

async function check(draft) {
  const version = JSON.parse(readFileSync('apps/desktop/package.json', 'utf8')).version
  const tag = 'v' + version
  const sha = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim()
  const beta = channelForVersion(version) === 'beta'
  const files = new Map()
  const names = Object.keys(keys).flatMap((triple) => [
    assetName(triple),
    assetName(triple) + '.sig',
    'SHA256SUMS-' + triple
  ])
  if (draft) {
    const gh = (...args) => execFileSync('gh', ['release', ...args, '-R', repo], { encoding: 'utf8' })
    const release = JSON.parse(gh('view', tag, '--json', 'tagName,targetCommitish,isDraft,isPrerelease,assets'))
    assert.ok(
      release.isDraft && release.tagName === tag && release.targetCommitish === sha && release.isPrerelease === beta,
      'Wrong draft, channel or commit'
    )
    assert.deepEqual(release.assets.map((a) => a.name).sort(), names.sort())
    const dir = mkdtempSync(join(tmpdir(), 'bytebite-draft-'))
    try {
      gh('download', tag, '--dir', dir)
      for (const name of names) files.set(name, readFileSync(join(dir, name)))
      verifyAssets(version, release.assets, files)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  } else {
    const api = 'https://api.github.com/repos/' + repo
    const releases = JSON.parse(await download(api + '/releases?per_page=100'))
    const release = releases.find((r) => r.tag_name === tag)
    assert.ok(release && !release.draft && release.prerelease === beta, 'Release missing from public update channel')
    assert.equal(JSON.parse(await download(api + '/commits/' + tag)).sha, sha)
    for (const name of names)
      files.set(name, await download('https://github.com/' + repo + '/releases/download/' + tag + '/' + name))
    verifyAssets(version, release.assets, files)
  }
  console.log(
    tag,
    sha,
    draft ? 'Draft verified.' : 'Anonymous downloads verified.',
    'Installation and restart still require app checks.'
  )
}

if (fileURLToPath(import.meta.url) === process.argv[1]) {
  const args = process.argv.slice(2)
  if (args.length !== 1 || !['--draft', '--public'].includes(args[0])) throw new Error('Choose --draft or --public')
  try {
    await check(args[0] === '--draft')
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
