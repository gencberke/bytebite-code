import type { DiagnosticsSource, DiagnosticsState } from '../app-source/diagnostics-source'
import type { LocalErrorLogSnapshot } from '../generated/contracts'

const closedLog: DiagnosticsState = { status: 'closed', path: '', content: '' }

/** Reads the host's filtered snapshot on demand. Closing the viewer supersedes an in-flight read. */
export class RealDiagnostics implements DiagnosticsSource {
  private state = closedLog
  private readonly listeners = new Set<() => void>()
  private readonly readLog: () => Promise<LocalErrorLogSnapshot>
  private generation = 0
  private closed = false

  readonly openProviderLogs?: () => Promise<void>

  constructor(readLog: () => Promise<LocalErrorLogSnapshot>, openProviderLogs?: () => Promise<void>) {
    this.openProviderLogs = openProviderLogs
    this.readLog = readLog
  }

  read = () => this.state

  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  openLog = () => {
    if (this.state.status === 'closed') void this.load()
  }

  retryLog = () => {
    if (this.state.status === 'error') void this.load()
  }

  closeLog = () => {
    if (this.state.status === 'closed') return
    this.generation++
    this.publish(closedLog)
  }

  close() {
    this.closed = true
    this.generation++
    this.state = closedLog
    this.listeners.clear()
  }

  private async load() {
    if (this.closed) return
    const generation = ++this.generation
    this.publish({ ...closedLog, status: 'loading' })
    let state: DiagnosticsState
    try {
      const { path, content, warning } = await this.readLog()
      state = { status: 'ready', path, content, warning: warning ?? undefined }
    } catch (error) {
      const message = error instanceof Error ? error.message : typeof error === 'string' ? error : ''
      state = { ...closedLog, status: 'error', error: message || 'The local error log could not be read.' }
    }
    if (generation === this.generation) this.publish(state)
  }

  private publish(state: DiagnosticsState) {
    this.state = state
    for (const listener of this.listeners) listener()
  }
}
