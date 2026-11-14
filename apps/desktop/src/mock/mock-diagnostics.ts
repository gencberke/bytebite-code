import type { DiagnosticsSource, DiagnosticsState } from '../app-source/diagnostics-source'
import type { MockClock } from './mock-clock'

export type DiagnosticsProfile = 'ready' | 'unavailable'

/** A simulated local log, with no filesystem access. */
export class MockDiagnostics implements DiagnosticsSource {
  private state: DiagnosticsState = { status: 'closed', path: '/mock/application/error.log', content: '' }
  private listeners = new Set<() => void>()
  private generation = 0
  private profile: DiagnosticsProfile = 'ready'
  private closed = false
  private clock: MockClock

  constructor(clock: MockClock) {
    this.clock = clock
  }
  read = () => this.state
  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private notify() {
    for (const listener of this.listeners) listener()
  }
  openLog() {
    if (this.closed || this.state.status === 'loading' || this.state.status === 'ready') return
    const generation = ++this.generation
    this.state = { ...this.state, status: 'loading', error: undefined }
    this.notify()
    this.clock.schedule(500, () => {
      if (this.closed || this.generation !== generation) return
      this.state =
        this.profile === 'unavailable'
          ? { ...this.state, status: 'error', error: 'Could not open the simulated log. Try again.' }
          : {
              ...this.state,
              status: 'ready',
              content: 'Simulated local log\nNo errors recorded in this mock session.\n'
            }
      this.notify()
    })
  }
  closeLog() {
    if (this.closed) return
    this.generation++
    this.state = { ...this.state, status: 'closed', error: undefined }
    this.notify()
  }
  retryLog() {
    if (this.state.status === 'error') this.openLog()
  }
  setProfile(profile: DiagnosticsProfile) {
    if (!this.closed) this.profile = profile
  }
  profileFor() {
    return this.profile
  }
  restart() {
    this.closeLog()
  }
  close() {
    this.closed = true
    this.generation++
    this.listeners.clear()
  }
}
