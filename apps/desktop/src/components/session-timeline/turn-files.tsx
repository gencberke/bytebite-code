import { useContext, useState } from 'react'
import { fileGlyph } from '@/components/files-panel/file-glyph'
import { Button } from '@/components/ui/button'
import { BarChartIcon, ChevronRightMdIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { fileNameOf } from '@/lib/path-names'
import { fileDestinations, OpenFileContext } from './file-reference'

export type TurnFileView = {
  /** From the workspace root; unique. */
  path: string
  /** "PowerPoint · 2.4 MB" */
  detail: string
}

const glyph = (name: string) => (/\.pptx$/i.test(name) ? BarChartIcon : fileGlyph(name))

/** More files than this fold behind "Show all". */
const shownAtFirst = 4

/**
 * The documents, pictures and recordings a Turn made or changed, below its reply (owner,
 * 2026-12-26). A diff says nothing about them, so each opens where the conversation's file links
 * go. Other changes stay in the changes line.
 */
export function TurnFiles({ files }: { files: TurnFileView[] }) {
  const openFile = useContext(OpenFileContext)
  const [all, setAll] = useState(false)
  if (!files.length) return null
  const shown = all ? files : files.slice(0, shownAtFirst)
  return (
    <section data-slot="turn-files" aria-label="Files from this turn" className="@container flex flex-col gap-2">
      <ul className="grid gap-2 @md:grid-cols-2">
        {shown.map((file) => {
          const name = fileNameOf(file.path)
          const Icon = glyph(name)
          const transfer = /\.(?:csv|tsv|svg)$/i.test(name) ? undefined : openFile?.offerDownload
          return (
            <li key={file.path} className="min-w-0 only:col-span-full">
              <RowButton
                disabled={!openFile}
                onClick={() => (transfer ? transfer(file.path) : openFile?.open({ path: file.path }))}
                title={file.path}
                aria-label={
                  transfer
                    ? `Transfer ${name}, ${file.detail}`
                    : `Open ${name}${openFile ? ` ${fileDestinations[openFile.destination]}` : ''}, ${file.detail}`
                }
                className="surface-inset gap-3 rounded-lg px-3 py-2"
              >
                <Icon aria-hidden="true" className="size-4 shrink-0 text-chat-foreground-faint" />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate text-sm text-chat-foreground">{name}</span>
                  <span className="truncate text-xs text-chat-foreground-faint">{file.detail}</span>
                </span>
                <ChevronRightMdIcon aria-hidden="true" className="size-4 shrink-0 text-chat-foreground-faint" />
              </RowButton>
            </li>
          )
        })}
      </ul>
      {files.length > shown.length ? (
        <Button variant="ghost" size="sm" className="self-start" onClick={() => setAll(true)}>
          Show all {files.length} files
        </Button>
      ) : null}
    </section>
  )
}
