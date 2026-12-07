import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { KeepAwakeSource } from '@/app-source/keep-awake-source'
import type { Command, CommandReceipt, KeepAwakeMode, KeepAwakeStatus } from '@/generated/contracts'

/** Emitted by the host (`STATUS_EVENT` in keep_awake.rs). */
const statusEvent = 'keep-awake-changed'
/** The saved mode the host follows (`KEEP_AWAKE_SETTING_KEY`). */
const settingKey = 'general.keepAwake'

/** The host's Keep awake status, read once and then followed through its events. */
export class RealKeepAwake implements KeepAwakeSource {
  private status: KeepAwakeStatus | undefined
  private closed = false
  private readonly listeners = new Set<() => void>()
  private readonly stop: Promise<() => void>
  private readonly submit: (command: Command) => Promise<CommandReceipt>

  constructor(submit: (command: Command) => Promise<CommandReceipt>) {
    this.submit = submit
    // Listen first, so no change falls between the read and the events; revisions order the two.
    this.stop = listen<KeepAwakeStatus>(statusEvent, (event) => this.adopt(event.payload))
    void this.stop
      .then(() => invoke<KeepAwakeStatus>('read_keep_awake'))
      .then(
        (status) => this.adopt(status),
        // A build without Keep awake shows no control.
        () => undefined
      )
  }

  read = () => this.status

  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  setMode = (mode: KeepAwakeMode, commandId: string) =>
    this.submit({ kind: 'saveSetting', commandId, setting: { key: settingKey, value: mode } })

  close() {
    this.closed = true
    this.listeners.clear()
    void this.stop.then((stop) => stop())
  }

  private adopt(status: KeepAwakeStatus) {
    if (this.closed || (this.status && status.revision <= this.status.revision)) return
    this.status = status
    for (const listener of this.listeners) listener()
  }
}
