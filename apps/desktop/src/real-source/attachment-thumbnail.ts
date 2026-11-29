/** Makes and releases the small picture a draft image shows in the composer (GEN-281). */
export type AttachmentThumbnails = {
  /**
   * An object URL for a square thumbnail of the prepared image, given as the File the renderer
   * holds or as a data URL. Rejects when it cannot be decoded.
   */
  create(image: Blob | string): Promise<string>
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
 * Crops the prepared image to its centre square, as the tile shows it, and scales it down to
 * `thumbnailEdge`. Only the thumbnail outlives the call: the decoded image and the canvas are
 * released before it returns, so a draft of many images holds a few kilobytes per tile.
 */
export async function createImageThumbnail(source: Blob | string): Promise<string> {
  const image = await decode(source)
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
