import { getDocument, PDFWorker, PDFDataRangeTransport, TextLayer } from 'pdfjs-dist/legacy/build/pdf.mjs'
import worker from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url'
import { pixelRatio, type DocumentPages, type ReadBytes } from './document-pages'
import './pdf-selection.css'

export async function openPdf(
  size: number,
  read: ReadBytes,
  signal: AbortSignal,
  fail: () => void
): Promise<DocumentPages> {
  class Ranges extends PDFDataRangeTransport {
    override requestDataRange(start: number, end: number) {
      void read(start, end)
        .then((bytes) => {
          if (!signal.aborted) this.onDataRange(start, bytes)
        })
        .catch(fail)
    }
  }
  const assets = new URL(import.meta.env.DEV ? '/node_modules/pdfjs-dist/' : '/pdfjs/', window.location.href).href
  // Custom desktop origins can look opaque to PDF.js. Use a local module
  // worker directly so parsing never silently falls back to the UI thread.
  const port = new Worker(worker, { type: 'module' })
  port.addEventListener('error', fail)
  const parser = PDFWorker.create({ port })
  const task = getDocument({
    worker: parser,
    range: new Ranges(size, null),
    rangeChunkSize: 128 * 1024,
    disableAutoFetch: true,
    disableStream: true,
    disableWorkerRendering: true,
    wasmUrl: assets + 'wasm/',
    cMapUrl: assets + 'cmaps/',
    standardFontDataUrl: assets + 'standard_fonts/',
    iccUrl: assets + 'iccs/',
    maxImageSize: 16_000_000,
    canvasMaxAreaInBytes: 32 * 1024 * 1024
  })
  signal.addEventListener(
    'abort',
    () => {
      // Let PDF.js release registered fonts before terminating its worker.
      // A broken document or worker must not hold the port indefinitely.
      const release = () => {
        parser.destroy()
        port.terminate()
      }
      const timeout = window.setTimeout(release, 1000)
      void task
        .destroy()
        .catch(() => {})
        .finally(() => {
          window.clearTimeout(timeout)
          if (!parser.destroyed) release()
        })
    },
    { once: true }
  )
  const pdf = await task.promise
  return {
    count: pdf.numPages,
    async aspect(index) {
      const viewport = (await pdf.getPage(index + 1)).getViewport({ scale: 1 })
      return viewport.height / viewport.width
    },
    async draw(host, index, width, request) {
      const page = await pdf.getPage(index + 1)
      request.throwIfAborted()
      const original = page.getViewport({ scale: 1 })
      const viewport = page.getViewport({ scale: width / original.width })
      const ratio = pixelRatio(width, viewport.height / width)
      const canvas = document.createElement('canvas')
      canvas.width = Math.ceil(width * ratio)
      canvas.height = Math.ceil(viewport.height * ratio)
      canvas.style.width = width + 'px'
      const render = page.render({ canvas, viewport, transform: [ratio, 0, 0, ratio, 0, 0] })
      const selection = document.createElement('div')
      selection.className = 'pdf-selection'
      selection.style.setProperty('--total-scale-factor', String(viewport.scale * page.userUnit))
      const layer = new TextLayer({ container: selection, viewport, textContentSource: page.streamTextContent() })
      request.addEventListener(
        'abort',
        () => {
          render.cancel()
          layer.cancel()
          page.cleanup()
        },
        { once: true }
      )
      await render.promise
      request.throwIfAborted()
      host.replaceChildren(canvas, selection)
      await layer.render()
    }
  }
}
