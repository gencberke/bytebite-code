import type { DocumentView } from './files-view'

export type DocumentPages = {
  count: number
  draw: (
    host: HTMLElement,
    index: number,
    space: { width: number; height: number },
    zoom: number,
    signal: AbortSignal
  ) => Promise<void>
}

export type ReadBytes = (start: number, end: number) => Promise<Uint8Array<ArrayBuffer>>

const mib = 1024 * 1024
const officeOptions = {
  mode: 'worker' as const,
  resourceLimits: { maxArchiveEntryBytes: 32 * mib, maxTotalInflatedBytes: 96 * mib, maxArchiveEntries: 4096 },
  xlsxWorksheetLimits: { maxRows: 50000, maxCells: 200000, maxOwnedUtf8Bytes: 16 * mib, maxJsonBytes: 32 * mib },
  workerTimeoutMs: 15000
}

export async function openDocument(
  view: DocumentView,
  host: HTMLElement,
  read: ReadBytes,
  signal: AbortSignal,
  fail: () => void
): Promise<DocumentPages | undefined> {
  if (view.format === 'pdf') {
    const { openPdf } = await import('./pdf-pages')
    signal.throwIfAborted()
    return openPdf(view.size, read, signal, fail)
  }
  const bytes = await read(0, view.size)
  signal.throwIfAborted()
  if (view.format === 'xlsx') {
    const { XlsxViewer } = await import('@silurus/ooxml/xlsx')
    signal.throwIfAborted()
    const sheet = new XlsxViewer(host, {
      ...officeOptions,
      enableHyperlinks: false,
      comments: false,
      onError: fail,
      onSheetChange: (index) => {
        view.location.index = index
      },
      onScaleChange: (zoom) => {
        view.location.zoom = zoom
      }
    })
    const { index, zoom } = view.location
    signal.addEventListener('abort', () => sheet.destroy(), { once: true })
    await sheet.load(bytes.buffer)
    signal.throwIfAborted()
    if (index > 0 && index < sheet.sheetCount) await sheet.goToSheet(index)
    if (zoom !== 1) sheet.setScale(zoom)
    return
  }
  const Document =
    view.format === 'docx'
      ? (await import('@silurus/ooxml/docx')).DocxDocument
      : (await import('@silurus/ooxml/pptx')).PptxPresentation
  signal.throwIfAborted()
  const book = await Document.load(bytes.buffer, officeOptions)
  if (signal.aborted) {
    book.destroy()
    return
  }
  signal.addEventListener('abort', () => book.destroy(), { once: true })
  await book.waitUntilLayoutComplete()
  return {
    count: 'pageCount' in book ? book.pageCount : book.slideCount,
    async draw(host, index, space, zoom, request) {
      const canvas = document.createElement('canvas')
      const ratio =
        'pageSize' in book
          ? book.pageSize(index).heightPt / book.pageSize(index).widthPt
          : book.slideHeight / book.slideWidth
      if (!Number.isFinite(ratio) || ratio <= 0 || ratio > 15) throw new Error('Invalid page size')
      const width = pageWidth(space, ratio, zoom)
      const options = { width, dpr: pixelRatio(width, ratio), imageResources: { decodedByteBudget: 32 * mib } }
      const bitmap =
        'renderPageToBitmap' in book
          ? await book.renderPageToBitmap(index, options)
          : await book.renderSlideToBitmap(index, options)
      try {
        request.throwIfAborted()
        canvas.width = bitmap.width
        canvas.height = bitmap.height
        const context = canvas.getContext('bitmaprenderer')
        if (context) context.transferFromImageBitmap(bitmap)
        else canvas.getContext('2d')!.drawImage(bitmap, 0, 0)
      } finally {
        bitmap.close()
      }
      canvas.style.width = width + 'px'
      canvas.style.height = 'auto'
      host.replaceChildren(canvas)
    }
  }
}

export function pageWidth(space: { width: number; height: number }, ratio: number, zoom: number) {
  return Math.max(1, Math.floor(Math.min(space.width, space.height / ratio, 1920) * zoom))
}

// Bound each rendered surface even on Retina displays and at high zoom.
export function pixelRatio(width: number, ratio: number) {
  return Math.min(
    window.devicePixelRatio || 1,
    2,
    Math.sqrt(6_000_000 / ratio) / width,
    8192 / (width * Math.max(1, ratio))
  )
}
