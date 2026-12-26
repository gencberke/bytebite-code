import {
  ArrowDownIcon,
  ArrowLeftIcon,
  ArrowRightIcon,
  ArrowUpIcon,
  CopyIcon,
  PlusIcon,
  ArrowRotateCwIcon,
  TerminalIcon,
  XIcon
} from '@/components/ui/icons'
import { useLayoutEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { IconButton } from '@/components/ui/icon-button'

import type { ToolProps, ToolReply } from './tool-actions'
import { TerminalSession } from './terminal-session'
import { message } from '@/lib/remote-transfer-binary'

interface Shell {
  id: string
  label: string
  fresh?: boolean
}

export default function TerminalPane({ peer, sessionId }: ToolProps) {
  const [items, setItems] = useState<Extract<ToolReply, { kind: 'terminals' }>['items']>([])
  const [active, setActive] = useState<Shell | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [closing, setClosing] = useState(false)
  const [creating, setCreating] = useState(false)
  const [label, setLabel] = useState('')
  const [refresh, setRefresh] = useState(0)
  const generation = useRef(0)
  const selected = useRef<Shell | null>(null)
  const { io, online } = peer

  useLayoutEffect(() => {
    const token = ++generation.current
    setBusy(false)
    setActive(null)
    setClosing(false)
    setCreating(false)
    setItems([])
    setError('')
    if (!online) return
    return () => {
      if (generation.current !== token) return
      generation.current++
      const shell = selected.current
      selected.current = null
      if (shell) void io({ kind: 'terminalDetach', sessionId, terminalId: shell.id }).catch(() => {})
    }
  }, [io, online, sessionId])

  useLayoutEffect(() => {
    if (!online || active) return
    let current = true
    setBusy(true)
    setError('')
    void io({ kind: 'terminalList', sessionId })
      .then((reply) => {
        if (!current) return
        if (reply.kind !== 'terminals') throw new Error('Could not list shells.')
        setItems(reply.items)
      })
      .catch((e) => {
        if (current) setError(message(e))
      })
      .finally(() => {
        if (current) setBusy(false)
      })
    return () => {
      current = false
    }
  }, [io, sessionId, online, active, refresh])

  async function connect(shell?: Shell) {
    if (!online || busy || active) return
    setError('')
    setBusy(true)
    const token = generation.current
    const name = shell?.label ?? (label.trim() || 'Shell ' + (items.length + 1))
    try {
      const reply = await io(
        shell
          ? { kind: 'terminalAttach', sessionId, terminalId: shell.id }
          : { kind: 'terminalOpen', sessionId, label: name, cols: 80, rows: 24 }
      )
      if (reply.kind !== 'terminal') throw new Error('Could not attach to this shell.')
      if (token !== generation.current) {
        void io({ kind: 'terminalDetach', sessionId, terminalId: reply.terminalId }).catch(() => {})
        return
      }
      selected.current = { id: reply.terminalId, label: name, fresh: !shell }
      setActive(selected.current)
      setCreating(false)
      setLabel('')
    } catch (e) {
      if (token === generation.current) setError(message(e))
    } finally {
      if (token === generation.current) setBusy(false)
    }
  }

  async function leave(close: boolean) {
    if (!active || busy || !online) return
    setBusy(true)
    setError('')
    const token = generation.current
    try {
      const reply = await io({ kind: close ? 'terminalClose' : 'terminalDetach', sessionId, terminalId: active.id })
      if (token !== generation.current) return
      if (reply.kind !== 'ok') throw new Error('The host did not confirm the change.')
      selected.current = null
      setClosing(false)
      setActive(null)
    } catch (e) {
      if (token === generation.current) setError(message(e))
    } finally {
      if (token === generation.current) setBusy(false)
    }
  }

  return (
    <>
      <div className="flex flex-wrap items-center justify-end gap-2">
        {active ? (
          <>
            <span className="mr-auto truncate font-medium">{active.label}</span>
            <Button variant="secondary" disabled={busy || !online} onClick={() => void leave(false)}>
              Detach
            </Button>
            <Button variant="destructive" disabled={busy || !online} onClick={() => setClosing(true)}>
              <XIcon />
              Close shell
            </Button>
          </>
        ) : (
          <>
            <IconButton label="Refresh shells" disabled={busy || !online} onClick={() => setRefresh((n) => n + 1)}>
              <ArrowRotateCwIcon />
            </IconButton>
            <Button disabled={busy || !online} onClick={() => setCreating(true)}>
              <PlusIcon />
              New shell
            </Button>
          </>
        )}
      </div>
      {error && (
        <div role="alert" className="flex flex-wrap items-center gap-2 text-destructive">
          {error}
          {active && (
            <Button
              variant="secondary"
              onClick={() => {
                void io({ kind: 'terminalDetach', sessionId, terminalId: active.id }).catch(() => {})
                selected.current = null
                setActive(null)
                setClosing(false)
              }}
            >
              Back to shells
            </Button>
          )}
        </div>
      )}
      {active && closing && (
        <div
          className="flex flex-col gap-2 py-2 [&_p]:text-muted-foreground [&_label]:space-y-1"
          role="alertdialog"
          aria-label="Close shell"
        >
          <strong className="font-medium">
            Close “{active.label}” on {peer.label}?
          </strong>
          <p>This ends running processes. Unsaved work may be lost.</p>
          <div className="flex flex-wrap items-center justify-end gap-2">
            <Button variant="secondary" disabled={busy} onClick={() => setClosing(false)}>
              Cancel
            </Button>
            <Button variant="destructive" disabled={busy || !online} onClick={() => void leave(true)}>
              End processes
            </Button>
          </div>
        </div>
      )}
      {!online ? (
        <p className="py-2 text-muted-foreground">
          Disconnected. Reattach when {peer.label} is online. Pending input will not be replayed.
        </p>
      ) : active ? (
        !busy && !error && <ConsoleView peer={peer} sessionId={sessionId} shell={active} />
      ) : (
        <div className="min-h-0 overflow-auto">
          {creating && (
            <form
              className="flex flex-col gap-2 py-2 [&_p]:text-muted-foreground [&_label]:space-y-1"
              onSubmit={(event) => {
                event.preventDefault()
                void connect()
              }}
            >
              <label>
                Shell name
                <Input
                  autoFocus
                  value={label}
                  placeholder={'Shell ' + (items.length + 1)}
                  maxLength={24}
                  onChange={(event) => setLabel(event.target.value)}
                />
              </label>
              <p>
                This runs a login shell as the desktop user on <strong className="font-medium">{peer.label}</strong>.
                Commands can access or delete files outside this workspace.
              </p>
              <div className="flex flex-wrap items-center justify-end gap-2">
                <Button variant="secondary" type="button" onClick={() => setCreating(false)}>
                  Cancel
                </Button>
                <Button type="submit" disabled={busy}>
                  Open shell
                </Button>
              </div>
            </form>
          )}
          {items.map((item) => (
            <div className="flex items-center gap-2 py-2 [&_svg]:size-4" key={item.id}>
              <TerminalIcon />
              <div className="min-w-0 flex-1 truncate">
                <strong className="font-medium">{item.label}</strong>
                <small className="block text-xs text-muted-foreground">{item.attached ? 'Attached' : 'Detached'}</small>
              </div>
              <Button variant="secondary" disabled={busy} onClick={() => void connect(item)}>
                Reattach
              </Button>
            </div>
          ))}
          {!items.length && !creating && !busy && !error && (
            <div className="flex flex-col items-center gap-2 py-6 text-center text-muted-foreground">
              <TerminalIcon />
              <strong className="font-medium">No open shells</strong>
              <span>Start a shell in this Session’s workspace on {peer.label}.</span>
            </div>
          )}
          {!!items.length && (
            <p className="py-2 text-muted-foreground">
              Detached shells stay available for 15 minutes. Only one connection can type or resize a shell.
            </p>
          )}
        </div>
      )}
    </>
  )
}

function ConsoleView({ peer, sessionId, shell }: ToolProps & { shell: Shell }) {
  const container = useRef<HTMLDivElement>(null)
  const terminal = useRef<TerminalSession | null>(null)
  const [ctrl, setCtrl] = useState(false)
  const [paste, setPaste] = useState<string | null>(null)
  const [ready, setReady] = useState(false)
  const [gap, setGap] = useState(false)
  const [error, setError] = useState('')
  const [exited, setExited] = useState(false)
  const io = peer.io
  useLayoutEffect(() => {
    if (!container.current) return
    const session = new TerminalSession(container.current, {
      io,
      sessionId,
      terminalId: shell.id,
      fresh: !!shell.fresh,
      onControl: setCtrl,
      onReady: setReady,
      onError: setError,
      onGap: () => setGap(true),
      onExit: () => setExited(true)
    })
    terminal.current = session
    return () => {
      terminal.current = null
      session.dispose()
    }
  }, [io, sessionId, shell.id, shell.fresh])
  return (
    <>
      {gap && (
        <div className="flex flex-wrap items-center gap-2 text-destructive">
          Older output was discarded. The visible screen may be incomplete.
        </div>
      )}
      {error && (
        <div className="flex flex-wrap items-center gap-2 text-destructive" role="alert">
          {error} Detach and reattach to recover. Pending input was discarded.
        </div>
      )}
      {exited && <div className="py-2 text-muted-foreground">Shell exited. Close the shell to clear this view.</div>}
      <div
        className="h-[calc(100dvh/2)] min-h-32 overflow-hidden rounded-md bg-background font-mono text-chat-code text-foreground"
        ref={container}
        aria-label={'Shell on ' + peer.label}
      />
      {paste !== null && (
        <div className="flex flex-col gap-2 py-2 [&_p]:text-muted-foreground [&_label]:space-y-1">
          <label>
            Paste into {shell.label} on {peer.label}
            <textarea
              className="block w-full rounded-md bg-background p-2 focus-field"
              autoFocus
              value={paste}
              onChange={(e) => setPaste(e.target.value)}
              placeholder="Paste text here"
            />
          </label>
          <div className="flex flex-wrap items-center justify-end gap-2">
            <span>Newlines may run commands.</span>
            <Button variant="secondary" onClick={() => setPaste(null)}>
              Cancel
            </Button>
            <Button
              disabled={!ready || !paste}
              onClick={() => {
                terminal.current?.paste(paste)
                setPaste(null)
              }}
            >
              Send
            </Button>
          </div>
        </div>
      )}
      <fieldset
        className="flex min-w-0 flex-wrap items-center gap-1"
        disabled={!ready}
        aria-label="Terminal keys"
        onMouseDown={(e) => e.preventDefault()}
      >
        <Button variant="ghost" aria-pressed={ctrl} onClick={() => terminal.current?.toggleControl()}>
          Ctrl
        </Button>
        {(
          [
            ['Ctrl+C', '\x03'],
            ['Esc', '\x1b'],
            ['Tab', '\t']
          ] as const
        ).map(([name, key]) => (
          <Button variant="secondary" key={name} onClick={() => terminal.current?.key(key)}>
            {name}
          </Button>
        ))}
        <IconButton label="Paste text" onClick={() => setPaste('')}>
          <CopyIcon />
        </IconButton>
        {(
          [
            ['Left', 'D', ArrowLeftIcon],
            ['Down', 'B', ArrowDownIcon],
            ['Up', 'A', ArrowUpIcon],
            ['Right', 'C', ArrowRightIcon]
          ] as const
        ).map(([name, key, Icon]) => (
          <IconButton key={name} label={name} onClick={() => terminal.current?.arrow(key)}>
            <Icon />
          </IconButton>
        ))}
      </fieldset>
    </>
  )
}
