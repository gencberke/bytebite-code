import type { RemoteAgentCall, RemoteMessageFile } from '../generated/contracts'
import { digest, encode } from '../lib/remote-transfer-binary.ts'
import type { Request } from './history-reader'

// Each block, including its base64 envelope, fits a single bounded agent
// request. Only one block is outstanding so control traffic keeps its slot.
const blockSize = 128 * 1024

export async function uploadMessageFiles(
  request: Request,
  intent: Extract<RemoteAgentCall, { kind: 'send' | 'start' }>,
  files: File[],
  valid: () => boolean
): Promise<RemoteMessageFile[]> {
  const manifest: RemoteMessageFile[] = []
  const check = () => {
    if (!valid()) throw new Error('The session changed. Check your draft before sending again.')
  }
  for (const [index, file] of files.entries()) {
    check()
    const bytes = await file.arrayBuffer()
    const sha256 = await digest(bytes)
    manifest.push({ name: file.name, sizeBytes: file.size, sha256 })
    for (let offset = 0; offset < bytes.byteLength; offset += blockSize) {
      check()
      const length = Math.min(blockSize, bytes.byteLength - offset)
      const reply = await request(
        {
          kind: 'messageBlock',
          sessionId: intent.sessionId,
          intentId: intent.intentId,
          index,
          offset,
          dataBase64: encode(new Uint8Array(bytes, offset, length))
        },
        'messageBlock'
      )
      if (reply.received !== offset + length) throw new Error('The host did not receive the complete attachment.')
    }
  }
  check()
  return manifest
}
