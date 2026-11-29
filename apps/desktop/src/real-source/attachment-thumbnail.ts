import type { MessageAttachmentContent } from '../generated/contracts'

/** Makes and releases the small picture a draft image shows in the composer (GEN-281). */
export type AttachmentThumbnails = {
  /** An object URL for a square thumbnail of the prepared image. Rejects when it cannot be decoded. */
  create(content: MessageAttachmentContent): Promise<string>
  revoke(url: string): void
}

/** Twice the 56px tile, so the picture stays sharp on a Retina display. */
const thumbnailEdge = 112

function decodeBase64(value: string): Uint8Array<ArrayBuffer> {
  const binary = atob(value)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index++) bytes[index] = binary.charCodeAt(index)
  return bytes
}

/**
 * Crops the prepared image to its centre square, as the tile shows it, and scales it down to
 * `thumbnailEdge`. Only the thumbnail outlives the call: the decoded image and the canvas are
 * released before it returns, so a draft of many images holds a few kilobytes per tile.
 */
export async function createImageThumbnail(content: MessageAttachmentContent): Promise<string> {
  const blob = new Blob([decodeBase64(content.dataBase64)], { type: content.attachment.mimeType })
  const image = await createImageBitmap(blob)
  const canvas = document.createElement('canvas')
  try {
    const side = Math.min(image.width, image.height)
    if (side === 0) throw new Error('The image has no pixels.')
    const edge = Math.min(thumbnailEdge, side)
    canvas.width = edge
    canvas.height = edge
    const context = canvas.getContext('2d')
    if (!context) throw new Error('The thumbnail could not be drawn.')
    context.drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, 0, 0, edge, edge)
    const thumbnail = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'))
    if (!thumbnail) throw new Error('The thumbnail could not be encoded.')
    return URL.createObjectURL(thumbnail)
  } finally {
    image.close()
    canvas.width = 0
    canvas.height = 0
  }
}

export const browserThumbnails: AttachmentThumbnails = {
  create: createImageThumbnail,
  revoke: (url) => URL.revokeObjectURL(url)
}
