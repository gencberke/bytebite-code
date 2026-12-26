import {
  ArrowUpIcon,
  ArrowRotateCwIcon,
  XIcon,
  CheckLgIcon,
  ChevronRightMdIcon,
  ArrowDownIcon,
  FileDocumentIcon,
  FolderIcon,
  PauseSmIcon,
  PlaySmIcon,
  FileUploadIcon
} from '@/components/ui/icons'
import { useLayoutEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'

import type { ToolProps, ToolReply } from './tool-actions'
import { message, MAX_FILE } from '@/lib/remote-transfer-binary'

import { useTransfer } from './use-transfer'

function size(bytes: number) {
  if (bytes < 1024) return bytes + ' B'
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KiB'
  return (bytes / (1024 * 1024)).toFixed(1) + ' MiB'
}

function join(folder: string, name: string) {
  return folder ? folder + '/' + name : name
}

function SaveFile({
  blob,
  path,
  saveDownload
}: {
  blob: Blob
  path: string
  saveDownload?: ToolProps['saveDownload']
}) {
  const name = path.split('/').pop() || 'download'
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const [url, setUrl] = useState('')
  useLayoutEffect(() => {
    if (saveDownload) return
    const next = URL.createObjectURL(blob)
    setUrl(next)
    return () => URL.revokeObjectURL(next)
  }, [blob, saveDownload])
  if (saveDownload)
    return (
      <>
        {error && (
          <span role="alert" className="text-destructive">
            {error}
          </span>
        )}
        <Button
          disabled={saving}
          onClick={async () => {
            setError('')
            setSaving(true)
            try {
              await saveDownload(name, blob)
            } catch (e) {
              setError(message(e))
            } finally {
              setSaving(false)
            }
          }}
        >
          <ArrowDownIcon />
          {saving ? 'Saving…' : 'Save file'}
        </Button>
      </>
    )
  return (
    <Button asChild>
      <a href={url} download={name}>
        <ArrowDownIcon />
        Save file
      </a>
    </Button>
  )
}

export function FilesPane(props: ToolProps & { offered?: string }) {
  const { peer, sessionId, offered } = props
  const { io, online } = peer
  const canRead = peer.scopes.includes('fileRead')
  const canWrite = peer.scopes.includes('fileWrite')
  const [folder, setFolder] = useState('')
  const [entries, setEntries] = useState<Extract<ToolReply, { kind: 'directory' }>['items']>([])
  const [after, setAfter] = useState<string | null>(null)
  const [next, setNext] = useState<string | null>(null)
  const [refresh, setRefresh] = useState(0)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')
  const [picked, setPicked] = useState<File | null>(null)
  const [path, setPath] = useState('')
  const picker = useRef<HTMLInputElement>(null)
  const transfer = useTransfer(props, () => {
    setAfter(null)
    setRefresh((n) => n + 1)
  })
  const { item, ticket, phase, saved, busy, replacement } = transfer
  const blocked = !!ticket || busy || !online || !!saved || !!picked
  const parts = folder ? folder.split('/') : []

  useLayoutEffect(() => {
    if (!online || !canRead || offered) {
      setLoading(false)
      setPicked(null)
      setAfter(null)
      return
    }
    let current = true
    setLoading(true)
    setError('')
    if (!after) {
      setEntries([])
      setNext(null)
    }
    void io({ kind: 'fileList', sessionId, path: folder, after })
      .then((reply) => {
        if (!current) return
        if (reply.kind !== 'directory') throw new Error('Host did not return a folder.')
        setEntries((items) => (after ? [...items, ...reply.items] : reply.items))
        setNext(reply.next)
      })
      .catch((e) => {
        if (current) setError(message(e))
      })
      .finally(() => {
        if (current) setLoading(false)
      })
    return () => {
      current = false
    }
  }, [after, canRead, folder, io, online, refresh, sessionId, offered])

  function navigate(destination: string) {
    setAfter(null)
    setFolder(destination)
    setPicked(null)
    setRefresh((n) => n + 1)
  }

  function choose(file: File) {
    transfer.clear()
    setError('')
    if (file.size > MAX_FILE) {
      setError('Choose a file up to 32 MiB.')
      return
    }
    if (ticket) {
      if (item?.upload) void transfer.upload(file, item.path)
    } else {
      setPicked(file)
      setPath(join(folder, file.name))
    }
  }

  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <span className="mr-auto text-muted-foreground">32 MiB limit</span>
        {canRead && !offered && (
          <IconButton label="Refresh folder" disabled={blocked || loading} onClick={() => navigate(folder)}>
            <ArrowRotateCwIcon />
          </IconButton>
        )}
        {canWrite && !offered && (
          <Button disabled={blocked} onClick={() => picker.current?.click()}>
            <FileUploadIcon />
            Upload
          </Button>
        )}
        <Input
          hidden
          type="file"
          ref={picker}
          onChange={(e) => {
            const file = e.target.files?.[0]
            e.target.value = ''
            if (file && canWrite && online && !busy) choose(file)
          }}
        />
      </div>
      {canRead && !offered && !blocked && (
        <nav aria-label="Workspace folder" className="flex shrink-0 items-center overflow-x-auto [&_svg]:size-4">
          <IconButton
            label="Parent folder"
            disabled={!folder || !online}
            onClick={() => navigate(parts.slice(0, -1).join('/'))}
          >
            <ArrowUpIcon />
          </IconButton>
          <Button size="sm" variant="ghost" disabled={!online} onClick={() => navigate('')}>
            Workspace
          </Button>
          {parts.map((name, i) => (
            <span className="flex items-center" key={i}>
              <ChevronRightMdIcon />
              <Button
                size="sm"
                variant="ghost"
                disabled={!online}
                onClick={() => navigate(parts.slice(0, i + 1).join('/'))}
              >
                <bdi>{name}</bdi>
              </Button>
            </span>
          ))}
        </nav>
      )}
      {!online && (
        <div className="flex flex-wrap items-center gap-2 text-destructive">
          Disconnected from {peer.label}. Transfers are paused.
        </div>
      )}
      <div className="min-h-0 overflow-auto">
        {picked && !ticket && !busy && (
          <form
            className="flex flex-col gap-2 py-2 [&_p]:text-muted-foreground [&_label]:space-y-1"
            onSubmit={(event) => {
              event.preventDefault()
              if (!online || !path) return
              setPicked(null)
              void transfer.upload(picked, path)
            }}
          >
            <strong className="font-medium">
              <bdi>{picked.name}</bdi> · {size(picked.size)}
            </strong>
            <label>
              Destination on {peer.label} · relative to workspace
              <Input
                required
                value={path}
                autoComplete="off"
                autoCapitalize="none"
                spellCheck={false}
                onChange={(e) => setPath(e.target.value)}
              />
            </label>
            <p>Only existing folders are supported. Writing code or configuration can run commands on the host.</p>
            <div className="flex flex-wrap items-center justify-end gap-2">
              <Button variant="secondary" type="button" onClick={() => setPicked(null)}>
                Cancel
              </Button>
              <Button type="submit" disabled={!online || !path}>
                Upload file
              </Button>
            </div>
          </form>
        )}
        {replacement && (
          <div
            className="flex flex-col gap-2 py-2 [&_p]:text-muted-foreground [&_label]:space-y-1"
            role="alertdialog"
            aria-label="Replace existing file"
          >
            <strong className="font-medium">Replace this file on {peer.label}?</strong>
            <bdi className="select-text font-mono text-xs">{replacement.path}</bdi>
            <p>
              The existing file ({size(replacement.size)}) will be replaced after verification. This cannot be undone.
            </p>
            <div className="flex flex-wrap items-center justify-end gap-2">
              <Button variant="secondary" onClick={() => transfer.decide(false)}>
                Cancel
              </Button>
              <Button variant="destructive" disabled={!online} onClick={() => transfer.decide(true)}>
                Replace file
              </Button>
            </div>
          </div>
        )}
        {!replacement && (ticket || busy) && (
          <div className="flex flex-col gap-2 py-2 [&_p]:text-muted-foreground [&_label]:space-y-1">
            <strong className="font-medium">
              {phase || 'Paused'} · {peer.label}
            </strong>
            {item && (
              <>
                <bdi className="select-text font-mono text-xs">{item.path}</bdi>
                <progress
                  aria-label={item.upload ? 'Upload progress' : 'Download progress'}
                  value={item.offset}
                  max={Math.max(1, item.size)}
                />
                <small className="block text-xs text-muted-foreground">
                  {size(item.offset)} of {size(item.size)} · {item.upload ? 'Upload' : 'Download'}
                </small>
              </>
            )}
            {!busy && (
              <small className="block text-xs text-muted-foreground">
                {item?.upload ? 'Reselect the original file to resume. ' : ''}The host discards inactive transfers after
                15 minutes.
              </small>
            )}
            <div className="flex flex-wrap items-center justify-end gap-2">
              {phase !== 'Committing' && phase !== 'Canceling' && (
                <Button variant="secondary" onClick={() => void transfer.cancel()}>
                  <XIcon />
                  Cancel
                </Button>
              )}
              {busy && (phase === 'Uploading' || phase === 'Downloading') && (
                <Button variant="secondary" onClick={transfer.pause}>
                  <PauseSmIcon />
                  Pause
                </Button>
              )}
              {!busy &&
                (item ? (
                  <Button
                    disabled={!online}
                    onClick={() => {
                      if (item.upload) picker.current?.click()
                      else void transfer.download(item.path)
                    }}
                  >
                    <PlaySmIcon />
                    {item.upload ? 'Select file to resume' : 'Resume'}
                  </Button>
                ) : (
                  <Button variant="secondary" disabled={!online} onClick={transfer.check}>
                    <ArrowRotateCwIcon />
                    Check status
                  </Button>
                ))}
            </div>
          </div>
        )}
        {saved && (
          <div className="flex flex-col gap-2 py-2 [&_p]:text-muted-foreground [&_label]:space-y-1" role="status">
            <strong className="font-medium">
              <CheckLgIcon className="inline size-4" /> {saved.blob ? 'Download verified' : 'Upload verified'} ·{' '}
              {peer.label}
            </strong>
            <bdi className="select-text font-mono text-xs">{saved.path}</bdi>
            <div className="flex flex-wrap items-center justify-end gap-2">
              <Button variant="secondary" onClick={transfer.clear}>
                Dismiss
              </Button>
              {saved.blob && <SaveFile blob={saved.blob} path={saved.path} saveDownload={props.saveDownload} />}
            </div>
          </div>
        )}
        {transfer.error && (
          <div className="flex flex-wrap items-center gap-2 text-destructive" role="alert">
            {transfer.error}
          </div>
        )}
        {error && (
          <div className="flex flex-wrap items-center gap-2 text-destructive" role="alert">
            {error}
          </div>
        )}
        {offered && canRead && !blocked && (
          <div className="flex flex-wrap items-center justify-between gap-2 py-2">
            <bdi className="select-text font-mono text-xs">{offered}</bdi>
            <Button onClick={() => void transfer.download(offered)}>
              <ArrowDownIcon />
              Download
            </Button>
          </div>
        )}
        {!canRead && !blocked && (
          <p className="py-2 text-muted-foreground">
            Upload to an existing workspace folder. Browsing and downloading require file read access.
          </p>
        )}
        {canRead && !offered && !blocked && (
          <>
            {entries.map((entry) => (
              <RowButton
                className="min-h-control-md px-2 py-1 text-row [&_svg]:size-4 [&_svg]:shrink-0"
                key={entry.name}
                aria-label={(entry.directory ? 'Open ' : 'Download ') + entry.name + ' on ' + peer.label}
                onClick={() => {
                  const destination = join(folder, entry.name)
                  if (entry.directory) navigate(destination)
                  else {
                    transfer.clear()
                    void transfer.download(destination)
                  }
                }}
              >
                {entry.directory ? <FolderIcon /> : <FileDocumentIcon />}
                <bdi className="min-w-0 flex-1 truncate">{entry.name}</bdi>
                {entry.directory ? (
                  <ChevronRightMdIcon />
                ) : (
                  <>
                    <small className="block text-xs text-muted-foreground">{size(entry.size)}</small>
                    <ArrowDownIcon />
                  </>
                )}
              </RowButton>
            ))}
            {!loading && !error && !entries.length && !next && (
              <div className="flex flex-col items-center gap-2 py-6 text-center text-muted-foreground">
                <FolderIcon />
                <strong className="font-medium">No supported files in this folder</strong>
                <span>Links, special files and files over 32 MiB are excluded.</span>
              </div>
            )}
            {loading && (
              <p role="status" className="py-2 text-muted-foreground">
                Reading folder…
              </p>
            )}
            {next && !loading && (
              <Button
                variant="secondary"
                className="mt-2"
                disabled={!online}
                onClick={() => {
                  setAfter(next)
                  setRefresh((n) => n + 1)
                }}
              >
                Show more
              </Button>
            )}
          </>
        )}
      </div>
    </>
  )
}
