import { readFile } from 'node:fs/promises'
import { join } from 'node:path'

export async function readFixturePair(captures, pair, themes) {
  const sides = [pair.design, pair.app].map(([name, region], index) => {
    const side = index === 0 ? 'fixture' : 'app'
    const capture = captures.get(name)
    const rect = capture?.rects[region]
    const page = capture?.rects.window?.width
    if (!(rect?.width > 0 && rect.height > 0 && page > 0))
      throw new Error(`${pair.id}: missing ${side} region ${region} in ${name}`)
    return { side, name, dir: capture.dir, rect, page }
  })

  const byTheme = new Map()
  for (const theme of themes) {
    const images = []
    for (const { side, name, dir, rect, page } of sides) {
      const filename = `${name}-${theme}.png`
      let png
      try {
        png = await readFile(join(dir, filename))
      } catch (error) {
        throw new Error(`${pair.id}: could not read ${side} image ${filename}`, { cause: error })
      }
      if (!png.length) throw new Error(`${pair.id}: empty ${side} image ${filename}`)
      images.push({ data: png.toString('base64'), rect, page })
    }
    byTheme.set(theme, images)
  }
  return byTheme
}

export async function renderFixturePair(browser, images, labels, theme) {
  // A pair of Retina screenshots can exceed the embedded driver's 2 MiB request limit.
  // Transfer large pairs in pieces, keeping both original PNGs for the canvas comparison.
  const chunkSize = 1024 * 1024
  if (images.reduce((size, image) => size + image.data.length, 0) > chunkSize) {
    const payload = JSON.stringify(images)
    for (let start = 0; start < payload.length; start += chunkSize) {
      await browser.execute(
        (chunk, first) => {
          if (first) window.__fixturePair = []
          window.__fixturePair.push(chunk)
        },
        payload.slice(start, start + chunkSize),
        start === 0
      )
    }
    images = null
  }
  const result = await browser.executeAsync(
    (images, labels, theme, done) => {
      if (!images) {
        const chunks = window.__fixturePair
        delete window.__fixturePair
        images = JSON.parse(chunks.join(''))
      }
      const load = async ({ data }) => {
        const image = new Image()
        image.src = `data:image/png;base64,${data}`
        await image.decode()
        return image
      }

      Promise.all(images.map(load))
        .then((sources) => {
          const gap = 16
          const labelHeight = 28
          const gapWidth = gap * (images.length + 1)
          const totalWidth = images.reduce((sum, { rect }) => sum + rect.width, 0)
          const maxHeight = Math.max(...images.map(({ rect }) => rect.height))
          const scale = Math.min(1, (1280 - gapWidth) / totalWidth, 790 / maxHeight)
          const width = gapWidth + totalWidth * scale
          const height = 2 * gap + labelHeight + maxHeight * scale
          const ratio = window.devicePixelRatio
          const canvas = document.createElement('canvas')
          canvas.width = Math.ceil(width * ratio)
          canvas.height = Math.ceil(height * ratio)
          const ctx = canvas.getContext('2d')
          ctx.scale(ratio, ratio)
          ctx.fillStyle = theme === 'dark' ? '#2a2a2a' : '#e8e8e8'
          ctx.fillRect(0, 0, width, height)
          ctx.font = '600 13px -apple-system, system-ui, sans-serif'
          ctx.textBaseline = 'top'

          let left = gap
          images.forEach(({ rect, page }, index) => {
            const source = sources[index]
            const pixels = source.naturalWidth / page
            const crop = [rect.x * pixels, rect.y * pixels, rect.width * pixels, rect.height * pixels]
            const top = gap + labelHeight
            const tileWidth = rect.width * scale
            const tileHeight = rect.height * scale
            if (
              crop[0] >= source.naturalWidth ||
              crop[1] >= source.naturalHeight ||
              rect.x + rect.width <= 0 ||
              rect.y + rect.height <= 0
            )
              throw new Error(`${labels[index]} region falls outside its screenshot`)
            ctx.fillStyle = theme === 'dark' ? '#eeeeee' : '#222222'
            ctx.fillText(labels[index], left, gap)
            ctx.drawImage(source, ...crop, left, top, tileWidth, tileHeight)
            ctx.strokeStyle = theme === 'dark' ? '#555555' : '#bbbbbb'
            ctx.strokeRect(left, top, tileWidth, tileHeight)
            left += tileWidth + gap
          })
          done({ data: canvas.toDataURL('image/png').split(',')[1] })
        })
        .catch((error) => done({ error: error.message }))
    },
    images,
    labels,
    theme
  )
  if (!result.data) throw new Error(result.error ?? 'Fixture pair has no image')
  return Buffer.from(result.data, 'base64')
}
