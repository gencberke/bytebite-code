import { lazy, Suspense, useImperativeHandle, useState, type Ref } from 'react'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger
} from '@/components/ui/dialog'
import { IconButton } from '@/components/ui/icon-button'
import { FileUploadIcon, TerminalIcon } from '@/components/ui/icons'
import type { RemotePeer } from '@/remote-source/peer'
import { FilesPane } from './files-pane'

const TerminalPane = lazy(() => import('./terminal-pane'))

export interface ToolProps {
  peer: RemotePeer
  sessionId: string
  saveDownload?: (name: string, blob: Blob) => Promise<void>
}

export type ToolReply = Awaited<ReturnType<RemotePeer['io']>>

export type FileTransferActions = { offerDownload(path: string): void }
type FileActions = { filesRef?: Ref<FileTransferActions> }

export function RemoteToolActions({ peer, sessionId, saveDownload, filesRef }: ToolProps & FileActions) {
  const identity = JSON.stringify([peer.accountId, peer.hostId, peer.deviceId, peer.grantId, sessionId, peer.scopes])
  const files = peer.scopes.includes('fileRead') || peer.scopes.includes('fileWrite')
  return (
    <>
      {peer.scopes.includes('terminal') && (
        <ToolDialog key={'terminal' + identity} peer={peer} sessionId={sessionId} terminal />
      )}
      {files && (
        <ToolDialog
          key={'files' + identity}
          peer={peer}
          sessionId={sessionId}
          saveDownload={saveDownload}
          terminal={false}
          filesRef={filesRef}
        />
      )}
    </>
  )
}

function ToolDialog({
  peer,
  sessionId,
  terminal,
  saveDownload,
  filesRef
}: ToolProps & FileActions & { terminal: boolean }) {
  const label = terminal ? 'Terminal' : 'Transfer files'
  // A card offers a single download in the existing transfer dialog.
  // No file or directory is read until the user chooses to transfer it.
  const [open, setOpen] = useState<boolean | string>(false)
  useImperativeHandle(filesRef, () => ({ offerDownload: (path) => setOpen(path) }), [])
  return (
    <Dialog open={!!open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <IconButton label={label} className="text-muted-foreground hover:text-foreground">
          {terminal ? <TerminalIcon /> : <FileUploadIcon />}
        </IconButton>
      </DialogTrigger>
      <DialogContent
        className="flex flex-col gap-3 overflow-y-auto p-4 text-row wrap-anywhere sm:max-w-2xl sm:p-6"
        style={{ maxHeight: 'calc(100dvh - 2rem - 2 * max(env(safe-area-inset-top), env(safe-area-inset-bottom)))' }}
        onEscapeKeyDown={(event) => {
          if (document.activeElement?.closest('.xterm')) event.preventDefault()
        }}
      >
        <DialogHeader className="pr-8">
          <DialogTitle>{label}</DialogTitle>
          <DialogDescription>{peer.label}</DialogDescription>
        </DialogHeader>
        {open &&
          (terminal ? (
            <Suspense fallback={<p role="status">Loading terminal…</p>}>
              <TerminalPane peer={peer} sessionId={sessionId} />
            </Suspense>
          ) : (
            <FilesPane
              offered={typeof open === 'string' ? open : undefined}
              peer={peer}
              sessionId={sessionId}
              saveDownload={saveDownload}
            />
          ))}
      </DialogContent>
    </Dialog>
  )
}
