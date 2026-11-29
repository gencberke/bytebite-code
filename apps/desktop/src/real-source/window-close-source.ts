import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { WindowCloseSource } from '@/app-source/window-close-source'

/** Emitted by the host (`CONFIRMATION_EVENT` in window_close.rs). */
const confirmationEvent = 'window-close-confirmation'

/** The host asks; the window answers. Cancel needs no host call: the host already kept the window. */
export class RealWindowClose implements WindowCloseSource {
  private open = false
  private readonly listeners = new Set<() => void>()
  private readonly stop: Promise<() => void>

  constructor() {
    this.stop = listen(confirmationEvent, () => this.show(true))
  }

  read = () => this.open

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  confirm = () => {
    this.show(false)
    void invoke('confirm_window_close')
  }

  cancel = () => this.show(false)

  close() {
    void this.stop.then((stop) => stop())
    this.listeners.clear()
  }

  private show(open: boolean) {
    if (this.open === open) return
    this.open = open
    for (const listener of this.listeners) listener()
  }
}
