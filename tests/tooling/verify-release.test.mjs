import assert from 'node:assert/strict'
import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto'
import { test } from 'node:test'
import { verifyUpdate } from '../../scripts/verify-release.mjs'

test('an updater package must match the installed key, payload and authenticated version', () => {
  const bytes = Buffer.from('release package')
  const { privateKey, publicKey } = generateKeyPairSync('ed25519')
  const id = randomBytes(8)
  const key = Buffer.concat([
    Buffer.from('Ed'),
    id,
    Buffer.from(publicKey.export({ format: 'jwk' }).x, 'base64url')
  ]).toString('base64')
  const signature = sign(null, createHash('blake2b512').update(bytes).digest(), privateKey)
  const packet = Buffer.concat([Buffer.from('ED'), id, signature]).toString('base64')
  const comment = (version) => 'timestamp:123\tfile:app\tversion:' + version
  const signed = sign(null, Buffer.concat([signature, Buffer.from(comment('1.2.3'))]), privateKey).toString('base64')
  const envelope = (version) =>
    Buffer.from(
      ['untrusted comment: test', packet, 'trusted comment: ' + comment(version), signed].join('\n')
    ).toString('base64')
  const valid = envelope('1.2.3')
  verifyUpdate(bytes, valid, '1.2.3', key)
  assert.throws(() => verifyUpdate(Buffer.from('modified'), valid, '1.2.3', key), /package signature/)
  assert.throws(() => verifyUpdate(bytes, valid, '1.2.4', key), /signed version/)
  assert.throws(() => verifyUpdate(bytes, envelope('1.2.4'), '1.2.4', key), /signed comment/)
  assert.throws(() => verifyUpdate(bytes, valid, '1.2.3', Buffer.alloc(42).toString('base64')), /signing key/)
})
