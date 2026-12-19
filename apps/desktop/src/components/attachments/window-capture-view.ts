export type CaptureSession = { id: string; title: string }

/** A single window, bound to the Session that requested it. */
export type WindowCaptureView = {
  id: string
  app: string
  title: string
  timeLabel: string
  session: CaptureSession
  imageUrl?: string
  appText?: string
  appTextTruncated?: boolean
}

export type DraftWindowCapture = WindowCaptureView & { imageUrl: string }
