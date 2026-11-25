// Reads a PNG into one luminance byte per pixel, for the scripts that turn the raw ByteBite
// pictures into app assets (build-brand-art.mjs) and into characters (bytebite-ascii.mjs).
import { readFileSync } from 'node:fs'
import { inflateSync } from 'node:zlib'

const PNG_SIGNATURE = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])
const CHANNELS = { 0: 1, 2: 3, 4: 2, 6: 4 }

/** Reads an 8-bit, non-interlaced PNG into one luminance byte per pixel. */
export function readLuminance(path) {
  const file = readFileSync(path)
  if (!file.subarray(0, 8).equals(PNG_SIGNATURE)) throw new Error(`${path} is not a PNG`)
  let header
  const data = []
  for (let at = 8; at < file.length;) {
    const length = file.readUInt32BE(at)
    const type = file.toString('latin1', at + 4, at + 8)
    const body = file.subarray(at + 8, at + 8 + length)
    if (type === 'IHDR') header = body
    if (type === 'IDAT') data.push(body)
    at += 12 + length
  }
  const width = header.readUInt32BE(0)
  const height = header.readUInt32BE(4)
  const channels = CHANNELS[header[9]]
  if (header[8] !== 8 || !channels || header[12] !== 0)
    throw new Error(`${path}: only 8-bit, non-interlaced PNGs are read`)

  const raw = inflateSync(Buffer.concat(data))
  const stride = width * channels
  const pixels = Buffer.alloc(stride * height)
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)]
    const row = y * (stride + 1) + 1
    for (let x = 0; x < stride; x++) {
      const left = x >= channels ? pixels[y * stride + x - channels] : 0
      const up = y > 0 ? pixels[(y - 1) * stride + x] : 0
      const upLeft = y > 0 && x >= channels ? pixels[(y - 1) * stride + x - channels] : 0
      let predicted = 0
      if (filter === 1) predicted = left
      else if (filter === 2) predicted = up
      else if (filter === 3) predicted = (left + up) >> 1
      else if (filter === 4) {
        const estimate = left + up - upLeft
        const toLeft = Math.abs(estimate - left)
        const toUp = Math.abs(estimate - up)
        const toUpLeft = Math.abs(estimate - upLeft)
        predicted = toLeft <= toUp && toLeft <= toUpLeft ? left : toUp <= toUpLeft ? up : upLeft
      }
      pixels[y * stride + x] = (raw[row + x] + predicted) & 255
    }
  }

  const luminance = Buffer.alloc(width * height)
  for (let i = 0; i < width * height; i++) {
    const at = i * channels
    luminance[i] =
      channels < 3 ? pixels[at] : Math.round(0.2126 * pixels[at] + 0.7152 * pixels[at + 1] + 0.0722 * pixels[at + 2])
  }
  return { width, height, luminance }
}

/**
 * Turns a box of the picture upside down, in place. The raw pictures draw ByteBite's mouth as an
 * arc that curves down; turned over, the same arc is a smile.
 */
export function flipBox({ width, luminance }, { x, y, width: boxWidth, height: boxHeight }) {
  for (let row = 0; row < boxHeight >> 1; row++) {
    const top = (y + row) * width + x
    const bottom = (y + boxHeight - 1 - row) * width + x
    // A copy: `slice` of a Buffer would be a view of the row about to be overwritten.
    const held = Uint8Array.from(luminance.subarray(top, top + boxWidth))
    luminance.copyWithin(top, bottom, bottom + boxWidth)
    luminance.set(held, bottom)
  }
}
