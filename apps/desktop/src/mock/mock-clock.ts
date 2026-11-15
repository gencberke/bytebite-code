import type { Clock } from '../lib/clock'

type Scheduled = { at: number; order: number; run: number; execute: () => void }

/** All simulated observations and presentation use this one ordered, resettable clock. */
export class MockClock implements Clock {
  private time: number
  private run = 1
  private order = 0
  private events: Scheduled[] = []
  private listeners = new Set<() => void>()
  private resetListeners = new Set<() => void>()
  private timer?: ReturnType<typeof setInterval>
  readonly epoch: number
  constructor(epoch = Date.UTC(2026, 10, 14, 10, 53)) {
    this.epoch = epoch
    this.time = epoch
  }
  now = () => this.time
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  subscribeReset = (listener: () => void) => {
    this.resetListeners.add(listener)
    return () => {
      this.resetListeners.delete(listener)
    }
  }
  private notify() {
    for (const listener of this.listeners) listener()
  }
  schedule(delay: number, execute: () => void) {
    this.events.push({ at: this.time + delay, order: ++this.order, run: this.run, execute })
    this.events.sort((a, b) => a.at - b.at || a.order - b.order)
  }
  advance = (milliseconds: number) => {
    if (milliseconds < 0 || !Number.isFinite(milliseconds))
      throw new Error('Clock must advance by a finite positive duration')
    const target = this.time + milliseconds
    const run = this.run
    while (this.events[0] && this.events[0].at <= target) {
      const event = this.events.shift()!
      if (event.run !== run) continue
      this.time = event.at
      event.execute()
      if (run !== this.run) return
    }
    this.time = target
    this.notify()
  }
  get playing() {
    return this.timer !== undefined
  }
  play = () => {
    if (!this.timer) this.timer = setInterval(() => this.advance(100), 100)
  }
  pause = () => {
    if (this.timer) clearInterval(this.timer)
    this.timer = undefined
  }
  reset = () => {
    this.run++
    this.order = 0
    this.events = []
    this.time = this.epoch
    for (const listener of this.resetListeners) listener()
    this.notify()
  }
  close() {
    this.pause()
    this.reset()
    this.listeners.clear()
    this.resetListeners.clear()
  }
}
