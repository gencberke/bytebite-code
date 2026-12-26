import { Button } from '@/components/ui/button'
import { ImageSquareIcon } from '@/components/ui/icons'
import { ScanLine } from 'lucide-react'
import { useEffect, useRef } from 'react'
import { parsePairLink, type PairLink } from './pair-link'

async function decode(source: HTMLVideoElement | ImageBitmap, canvas: HTMLCanvasElement) {
  const { default: jsQR } = await import('jsqr')
  const width = source instanceof HTMLVideoElement ? source.videoWidth : source.width
  const height = source instanceof HTMLVideoElement ? source.videoHeight : source.height
  if (!width || !height) return null
  const scale = Math.min(1, (source instanceof HTMLVideoElement ? 900 : 1800) / Math.max(width, height))
  canvas.width = Math.max(1, Math.round(width * scale))
  canvas.height = Math.max(1, Math.round(height * scale))
  const ctx = canvas.getContext('2d', { willReadFrequently: true })
  if (!ctx) throw new Error('Image processing unavailable')
  ctx.drawImage(source, 0, 0, canvas.width, canvas.height)
  const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height)
  return jsQR(pixels.data, pixels.width, pixels.height)?.data ?? null
}

export function Scan({
  accept,
  cancel,
  file
}: {
  accept: (link: PairLink) => void
  cancel: (error?: string) => void
  file?: File
}) {
  const video = useRef<HTMLVideoElement>(null)
  useEffect(() => {
    let stopped = false
    let stream: MediaStream | undefined
    let timer: number | undefined
    const player = video.current
    const canvas = document.createElement('canvas')
    function stop() {
      stopped = true
      window.clearTimeout(timer)
      stream?.getTracks().forEach((track) => track.stop())
      if (player && player.srcObject === stream) player.srcObject = null
      canvas.width = canvas.height = 0
      document.removeEventListener('visibilitychange', hidden)
    }
    function finish(value: string | null) {
      if (stopped) return
      stop()
      const link = value && parsePairLink(value)
      if (link) accept(link)
      else
        cancel(
          value
            ? 'This QR code is not a pairing link for this server.'
            : 'No QR code found. Try a closer image or enter the code.'
        )
    }
    function hidden() {
      if (document.hidden && !stopped) {
        stop()
        cancel('Scanning stopped while the app was hidden.')
      }
    }
    async function frame() {
      if (stopped || !player) return
      try {
        const result = player.readyState >= 2 ? await decode(player, canvas) : null
        if (stopped) return
        if (result !== null) finish(result)
        else timer = window.setTimeout(frame, 240)
      } catch {
        if (!stopped) cancel('Unable to scan the camera feed. Try a QR image or enter the code.')
      }
    }
    async function scan() {
      try {
        if (file) {
          if (file.size > 16 * 1024 * 1024 || !['image/png', 'image/jpeg', 'image/webp'].includes(file.type)) {
            cancel('Choose a PNG, JPEG or WebP image up to 16 MB.')
            return
          }
          const bitmap = await createImageBitmap(file)
          try {
            if (!stopped) finish(await decode(bitmap, canvas))
          } finally {
            bitmap.close()
          }
          return
        }
        if (!player) return
        stream = await navigator.mediaDevices.getUserMedia({
          video: { facingMode: { ideal: 'environment' } },
          audio: false
        })
        if (stopped) {
          stop()
          return
        }
        stream.getVideoTracks()[0]?.addEventListener('ended', () => {
          if (!stopped) cancel('Camera disconnected. Scan again or enter the code.')
        })
        player.srcObject = stream
        await player.play()
        void frame()
      } catch {
        if (!stopped)
          cancel(
            file
              ? 'Cannot read this image. Try a screenshot or enter the code.'
              : 'Camera unavailable. Check camera permission, select an image or enter the code.'
          )
      }
    }
    document.addEventListener('visibilitychange', hidden)
    queueMicrotask(() => {
      if (!stopped) void scan()
    })
    return stop
  }, [file, accept, cancel])
  return (
    <div className="bbp-scan">
      {!file && <video ref={video} playsInline muted aria-label="Pairing QR camera preview" />}
      <p role="status">{file ? 'Reading QR image…' : 'Point the camera at the pairing QR code on your computer.'}</p>
      <Button type="button" variant="outline" onClick={() => cancel()}>
        Stop scanning
      </Button>
    </div>
  )
}

export function ScanButtons({ scan }: { scan: (file?: File) => void }) {
  const input = useRef<HTMLInputElement>(null)
  return (
    <div className="bbp-actions">
      <Button type="button" variant="outline" onClick={() => scan()}>
        <ScanLine size={17} />
        Scan QR
      </Button>
      <Button type="button" variant="outline" onClick={() => input.current?.click()}>
        <ImageSquareIcon size={17} />
        QR image
      </Button>
      <input
        ref={input}
        hidden
        type="file"
        accept="image/png,image/jpeg,image/webp"
        aria-label="Choose QR image"
        onChange={(e) => {
          const file = e.currentTarget.files?.[0]
          e.currentTarget.value = ''
          if (file) scan(file)
        }}
      />
    </div>
  )
}
