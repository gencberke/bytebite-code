/** Makes and releases the small picture an attachment shows in the composer or chat. */
export type AttachmentThumbnails = {
  /**
   * An object URL for a thumbnail of the prepared image, given as the File the renderer
   * holds or as a data URL. Rejects when it cannot be decoded.
   */
  create(image: Blob | string, layout?: 'square' | 'message'): Promise<string>
  revoke(url: string): void
}

/** Twice the 56px tile, so the picture stays sharp on a Retina display. */
const thumbnailEdge = 112

/**
 * A data URL decodes in the webview's image pipeline rather than byte by byte in script, so a
 * large screenshot does not stall typing. The webview's policy allows data images, not data fetches.
 */
async function decode(image: Blob | string): Promise<ImageBitmap> {
  if (typeof image !== 'string') return createImageBitmap(image)
  const element = new Image()
  element.src = image
  await element.decode()
  return createImageBitmap(element)
}

/**
 * Drafts and the queue use square crops. A sent image keeps the full frame at up to
 * twice its chat tile size. Only the small object URL survives decoding.
 */
export async function createImageThumbnail(
  source: Blob | string,
  layout: 'square' | 'message' = 'square'
): Promise<string> {
  const image = await decode(source)
  const canvas = document.createElement('canvas')
  try {
    const side = Math.min(image.width, image.height)
    if (side === 0) throw new Error('The image has no pixels.')
    const width = layout === 'message' ? image.width : side
    const height = layout === 'message' ? image.height : side
    const scale = Math.min(1, layout === 'message' ? Math.min(448 / width, 288 / height) : thumbnailEdge / side)
    canvas.width = Math.max(1, Math.round(width * scale))
    canvas.height = Math.max(1, Math.round(height * scale))
    const context = canvas.getContext('2d')
    if (!context) throw new Error('The thumbnail could not be drawn.')
    context.drawImage(
      image,
      (image.width - width) / 2,
      (image.height - height) / 2,
      width,
      height,
      0,
      0,
      canvas.width,
      canvas.height
    )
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
