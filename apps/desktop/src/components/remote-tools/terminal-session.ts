import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import '@xterm/xterm/css/xterm.css'
import type { RemotePeer } from '@/remote-source/peer'
import { decode, encode, message } from '@/lib/remote-transfer-binary'

const INPUT = 16 * 1024
const OUTPUT = 64 * 1024

interface Options {
  io: RemotePeer['io']
  sessionId: string
  terminalId: string
  fresh: boolean
  onError: (error: string) => void
  onReady: (ready: boolean) => void
  onExit: () => void
  onGap: () => void
  onControl: (active: boolean) => void
}

// One instance per explicitly attached shell. No queued input survives it.
export class TerminalSession {
  private readonly terminal: Terminal
  private readonly fit = new FitAddon()
  private readonly observer: ResizeObserver
  private readonly encoder = new TextEncoder()
  private readonly options: Options
  private readonly target: { terminalId: string; sessionId: string }
  private timer?: number
  private resizeTimer?: number
  private stopped = false
  private disposed = false
  private live = false
  private control = false
  private resizing = false
  private size = ''
  private sending = false
  private readonly pending = new Uint8Array(256 * 1024)
  private queued = 0
  private offset = 0
  private historyLimit?: number

  constructor(node: HTMLElement, options: Options) {
    this.options = options
    this.target = { sessionId: options.sessionId, terminalId: options.terminalId }
    const style = getComputedStyle(node)
    const term = new Terminal({
      fontSize: parseFloat(style.fontSize),
      fontFamily: style.fontFamily,
      cursorBlink: true,
      scrollback: 3000,
      allowProposedApi: false,
      disableStdin: true,
      theme: {
        background: style.backgroundColor,
        foreground: style.color,
        cursor: style.color,
        cursorAccent: style.backgroundColor
      },
      linkHandler: { activate: () => {} }
    })
    this.terminal = term
    term.loadAddon(this.fit)
    term.open(node)
    // No remote hyperlinks, notifications, clipboard queries or mutations.
    for (const osc of [8, 9, 52, 777, 1337]) term.parser.registerOscHandler(osc, () => true)
    // Focus changes when the paste sheet closes. A ConPTY host can treat the
    // generated Escape as Clear Line and execute "[I" instead of the paste.
    // Keep real input (including pasted escape sequences) on the normal path.
    term.parser.registerCsiHandler({ prefix: '?', final: 'h' }, (modes) => modes.length === 1 && modes[0] === 1004)
    term.onData((data) => this.send(data))
    term.onBinary((data) => this.queue(Uint8Array.from(data, (c) => c.charCodeAt(0))))
    this.observer = new ResizeObserver(() => {
      window.clearTimeout(this.resizeTimer)
      this.resizeTimer = window.setTimeout(() => this.resize(), 100)
    })
    this.observer.observe(node)
    if (options.fresh) this.enable()
    else this.resize()
    void this.poll()
  }

  private enable() {
    this.live = true
    this.terminal.options.disableStdin = false
    this.options.onReady(true)
    this.resize()
    if (window.matchMedia('(pointer: fine)').matches) this.terminal.focus()
  }

  private resize() {
    if (this.stopped || this.resizing) return
    const proposed = this.fit.proposeDimensions()
    if (!proposed || !Number.isFinite(proposed.cols) || !Number.isFinite(proposed.rows)) return
    const cols = Math.min(512, Math.max(2, proposed.cols))
    const rows = Math.min(256, Math.max(1, proposed.rows))
    const size = cols + 'x' + rows
    if (size === this.size) return
    this.terminal.resize(cols, rows)
    if (!this.live) return
    this.size = size
    this.resizing = true
    void this.options
      .io({ kind: 'terminalResize', ...this.target, cols, rows })
      .then((result) => {
        if (result.kind !== 'ok') throw new Error('The host could not resize this shell.')
        this.resizing = false
        this.resize()
      })
      .catch((error) => this.fail(error))
  }

  private async poll() {
    if (this.stopped) return
    try {
      // Restore history with snapshots so a quiet shell is immediately usable.
      // Once live, keep just one read outstanding until output or the host timeout.
      const reply = await this.options.io({
        kind: 'terminalRead',
        ...this.target,
        offset: this.offset,
        wait: this.live
      })
      if (this.stopped) return
      if (reply.kind !== 'output' || reply.offset < this.offset || (reply.offset !== this.offset && !reply.gap))
        throw new Error('Unexpected terminal output position.')
      const bytes = decode(reply.data, OUTPUT)
      if (reply.nextOffset !== reply.offset + bytes.length) throw new Error('Incomplete terminal output.')
      // The host retains at most 1 MiB. Even a continuously printing job
      // must become interruptible once this initial history is exhausted.
      this.historyLimit ??= reply.offset + 1024 * 1024
      if (reply.gap) {
        this.options.onGap()
        this.terminal.reset()
      }
      // Wait for parsing before advancing the cursor. During restoration
      // xterm cannot send responses to old device queries back to the shell.
      if (bytes.length) await new Promise<void>((done) => this.terminal.write(bytes, done))
      if (this.stopped) return
      this.offset = reply.nextOffset
      if (reply.exited) {
        this.stop()
        this.options.onExit()
        return
      }
      if (!this.live && (bytes.length < OUTPUT || this.offset >= this.historyLimit)) this.enable()
      const delay = document.hidden && bytes.length < OUTPUT ? 1500 : 0
      this.timer = window.setTimeout(() => void this.poll(), delay)
    } catch (error) {
      this.fail(error)
    }
  }

  private queue(bytes: Uint8Array) {
    if (!this.live || this.stopped) return
    if (this.queued + bytes.length > this.pending.length) {
      this.fail(new Error('Terminal input limit reached. Check the shell before typing again.'))
      return
    }
    this.pending.set(bytes, this.queued)
    this.queued += bytes.length
    void this.flush()
  }

  private async flush() {
    if (this.sending || this.stopped) return
    this.sending = true
    try {
      while (!this.stopped && this.queued) {
        // Coalesce keystrokes that arrived while awaiting the previous acknowledgement.
        const count = Math.min(INPUT, this.queued)
        const data = encode(this.pending.subarray(0, count))
        this.pending.copyWithin(0, count, this.queued)
        this.queued -= count
        const result = await this.options.io({ kind: 'terminalInput', ...this.target, data })
        if (result.kind !== 'ok') throw new Error('Input was not acknowledged.')
      }
    } catch (error) {
      this.fail(error)
    } finally {
      this.sending = false
    }
  }

  toggleControl() {
    this.control = !this.control
    this.options.onControl(this.control)
    this.terminal.focus()
  }

  send(text: string) {
    if (!this.live || this.stopped) return
    if (this.control) {
      this.control = false
      this.options.onControl(false)
      if (text.length === 1) text = String.fromCharCode(text.toUpperCase().charCodeAt(0) & 31)
    }
    this.queue(this.encoder.encode(text))
  }

  arrow(key: string) {
    this.key((this.terminal.modes.applicationCursorKeysMode ? '\x1bO' : '\x1b[') + key)
  }

  key(text: string) {
    this.send(text)
    this.terminal.focus()
  }

  paste(text: string) {
    if (!this.live || this.stopped) return
    this.terminal.paste(text)
    this.terminal.focus()
  }

  private fail(error: unknown) {
    if (this.stopped) return
    this.stop()
    this.options.onError(message(error))
  }

  stop() {
    if (this.stopped) return
    this.stopped = true
    this.live = false
    this.queued = 0
    this.pending.fill(0)
    this.observer.disconnect()
    window.clearTimeout(this.timer)
    window.clearTimeout(this.resizeTimer)
    this.terminal.options.disableStdin = true
    this.options.onReady(false)
  }

  dispose() {
    if (this.disposed) return
    this.disposed = true
    this.stop()
    this.terminal.dispose()
  }
}
