import type { ResourceUsageSource } from '@/app-source/resource-usage-source'
import type { Command, CommandReceipt, EngineEvent, ResourceUsageSample } from '@/generated/contracts'

/** Whether the window shows, and its changes; a headless source is always shown. */
export type WindowVisibility = { hidden(): boolean; onChange(listener: () => void): () => void }

const documentVisibility: WindowVisibility = {
  hidden: () => globalThis.document?.hidden ?? false,
  onChange: (listener) => {
    globalThis.document?.addEventListener?.('visibilitychange', listener)
    return () => globalThis.document?.removeEventListener?.('visibilitychange', listener)
  }
}

/**
 * Holds the window's one watch: the engine samples while a readout is held and the window shows,
 * and never otherwise. Samples arrive as engine events; one from an older watch or out of order is
 * ignored.
 */
export class RealResourceUsage implements ResourceUsageSource {
  private sample: ResourceUsageSample | undefined
  private holders = 0
  /** What the engine was last told; undefined after a lost command, so the next change says it again. */
  private told: boolean | undefined = false
  private closed = false
  private readonly listeners = new Set<() => void>()
  private readonly stopVisibility: () => void
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly commandId: () => string
  private readonly visibility: WindowVisibility

  constructor(
    submit: (command: Command) => Promise<CommandReceipt>,
    commandId: () => string,
    visibility: WindowVisibility = documentVisibility
  ) {
    this.submit = submit
    this.commandId = commandId
    this.visibility = visibility
    this.stopVisibility = visibility.onChange(() => this.tell())
  }

  read = () => this.sample

  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  watch = () => {
    this.holders++
    this.tell()
    let released = false
    return () => {
      if (released) return
      released = true
      this.holders--
      this.tell()
    }
  }

  event(event: EngineEvent) {
    if (this.closed || event.update.kind !== 'resourceUsageChanged') return
    const sample = event.update.sample
    const current = this.sample
    if (
      current &&
      (sample.generation < current.generation ||
        (sample.generation === current.generation && sample.sequence <= current.sequence))
    )
      return
    this.sample = sample
    for (const listener of this.listeners) listener()
  }

  close() {
    this.holders = 0
    this.tell()
    this.closed = true
    this.stopVisibility()
    this.listeners.clear()
  }

  private tell() {
    if (this.closed) return
    const watching = this.holders > 0 && !this.visibility.hidden()
    if (watching === this.told) return
    this.told = watching
    void this.submit({ kind: 'watchResourceUsage', commandId: this.commandId(), watching }).then(
      (receipt) => {
        if (!receipt.accepted && this.told === watching) this.told = undefined
      },
      () => {
        if (this.told === watching) this.told = undefined
      }
    )
  }
}
