// DRAFT, not approved (owner asked for it on 2027-01-01): a file in the Files tab, shown as what it
// is. One header serves every type: where the file is, what changed in it, and the one or two
// controls its type needs. Everything else is in the "···" menu. Nothing here is connected.
import { Fragment, useState, type ReactNode } from 'react'
import Markdown, { type Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { markdownDocumentComponents } from '@/components/session-timeline/chat-markdown'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { ChevronLeftMdIcon, ChevronRightMdIcon, DotsHorizontalIcon, MinusIcon, PlusIcon } from '@/components/ui/icons'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { cn } from '@/lib/class-names'
import { languageOf, ReaderCode, type ReaderLineView } from './reader-code-draft'

const ignore = () => undefined

export type ReaderFileView = {
  path: string
  /** What the working tree changed since the last commit. */
  counts?: { additions: number; deletions: number }
} & (
  | { kind: 'code'; lines: ReaderLineView[] }
  | { kind: 'markdown'; text: string }
  | { kind: 'pages'; pages: ReactNode[]; total: number }
  | { kind: 'table'; header: string[]; rows: string[][]; total: number }
  | { kind: 'image'; picture: ReactNode; detail: string }
)

/** "apps / desktop / src / **side-panels.ts**". The folders give way first. */
function Breadcrumb({ path }: { path: string }) {
  const folders = path.split('/')
  const name = folders.pop()
  return (
    <p title={path} className="flex min-w-0 flex-1 items-baseline text-row">
      <span className="min-w-0 truncate text-muted-foreground">
        {folders.map((folder, index) => (
          <Fragment key={index}>
            {folder}
            <span className="px-1 text-muted-foreground">/</span>
          </Fragment>
        ))}
      </span>
      <span className="max-w-full shrink-0 truncate text-foreground">{name}</span>
    </p>
  )
}

export function ReaderHeader({
  file,
  showChanges,
  onShowChanges,
  children
}: {
  file: ReaderFileView
  showChanges: boolean
  onShowChanges: (show: boolean) => void
  children?: ReactNode
}) {
  return (
    <div className="flex h-control-lg shrink-0 items-center gap-1 pr-2 pl-4">
      <Breadcrumb path={file.path} />
      {file.counts ? (
        <Button
          size="xs"
          variant="ghost"
          aria-pressed={showChanges}
          title={showChanges ? 'Hide changes' : 'Show changes'}
          onClick={() => onShowChanges(!showChanges)}
          className={cn(showChanges && 'bg-accent')}
        >
          <ChangeCounts {...file.counts} />
        </Button>
      ) : null}
      {children}
      {file.kind === 'code' || file.kind === 'markdown' ? (
        <CopyButton text={file.path} label="Copy file" className="text-muted-foreground" />
      ) : null}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton size="xs" label="File actions" className="text-muted-foreground">
            <DotsHorizontalIcon />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem>Open in VS Code</DropdownMenuItem>
          <DropdownMenuItem>Copy path</DropdownMenuItem>
          <DropdownMenuItem>Expand</DropdownMenuItem>
          {file.kind === 'code' ? (
            <>
              <DropdownMenuSeparator />
              <DropdownMenuCheckboxItem checked>Wrap lines</DropdownMenuCheckboxItem>
            </>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  )
}

const remarkPlugins = [remarkGfm]
/** A document, not a chat reply: real heading steps and a reading measure. */
const documentComponents: Components = {
  ...markdownDocumentComponents,
  h1: ({ children }) => <h2 className="mb-3 text-title text-chat-foreground-strong">{children}</h2>,
  h2: ({ children }) => (
    <h3 className="mt-8 mb-2 border-b pb-1.5 text-reading font-medium text-chat-foreground-strong">{children}</h3>
  ),
  h3: ({ children }) => <h4 className="mt-6 mb-1 text-row font-medium text-chat-foreground-strong">{children}</h4>,
  a: ({ children }) => <span className="underline underline-offset-4">{children}</span>,
  input: ({ checked }) => (
    <Checkbox checked={checked} disabled aria-label={checked ? 'Completed task' : 'Incomplete task'} className="mr-2" />
  )
}

function MarkdownBody({ text }: { text: string }) {
  return (
    <div data-slot="chat-markdown" className="mx-auto max-w-160 px-8 pt-4 pb-12 text-reading text-chat-foreground">
      <Markdown skipHtml remarkPlugins={remarkPlugins} components={documentComponents}>
        {text}
      </Markdown>
    </div>
  )
}

/** Pages lie on a desk a step darker than the panel; the page number and zoom float over them. */
function PagesBody({ pages, total }: { pages: ReactNode[]; total: number }) {
  const [page, setPage] = useState(1)
  return (
    <div className="relative min-h-0 flex-1 bg-inset">
      <div className="flex h-full flex-col items-center gap-4 overflow-auto px-6 pt-6 pb-16">
        {pages.map((content, index) => (
          <div key={index} aria-label={`Page ${index + 1}`} role="group" className="w-full shrink-0 shadow-xs">
            {content}
          </div>
        ))}
      </div>
      <div className="surface-floating absolute bottom-4 left-1/2 flex -translate-x-1/2 items-center gap-0.5 rounded-full px-1.5 py-1 text-xs tabular-nums">
        <IconButton size="xs" label="Previous page" disabled={page === 1} onClick={() => setPage(page - 1)}>
          <ChevronLeftMdIcon />
        </IconButton>
        <span className="px-1">
          {page} <span className="text-muted-foreground">of {total}</span>
        </span>
        <IconButton size="xs" label="Next page" disabled={page === total} onClick={() => setPage(page + 1)}>
          <ChevronRightMdIcon />
        </IconButton>
        <span aria-hidden="true" className="mx-1 h-3 border-l" />
        <IconButton size="xs" label="Zoom out" onClick={ignore}>
          <MinusIcon />
        </IconButton>
        <span className="px-1">Fit</span>
        <IconButton size="xs" label="Zoom in" onClick={ignore}>
          <PlusIcon />
        </IconButton>
      </div>
    </div>
  )
}

const numeric = (value: string) => /^[−-]?[\d,.]+%?$/.test(value)

/** The first row names the columns and stays; numbers line up at the right. */
function TableBody({ header, rows, total }: { header: string[]; rows: string[][]; total: number }) {
  return (
    <>
      <div className="min-h-0 flex-1 overflow-auto">
        <table className="w-full border-separate border-spacing-0 text-left text-row tabular-nums">
          <thead>
            <tr>
              <th className="sticky top-0 w-10 border-b bg-editor-surface" aria-label="Row" />
              {header.map((name, column) => (
                <th
                  key={name}
                  scope="col"
                  className={cn(
                    'sticky top-0 border-b bg-editor-surface px-3 py-2 text-xs font-medium whitespace-nowrap text-muted-foreground',
                    numeric(rows[0]?.[column] ?? '') && 'text-right'
                  )}
                >
                  {name}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((row, index) => (
              <tr key={index} className="hover:bg-accent">
                <th scope="row" className="py-1.5 pr-2 text-right text-xs font-normal text-muted-foreground">
                  {index + 1}
                </th>
                {row.map((value, column) => (
                  <td key={column} className={cn('px-3 py-1.5 whitespace-nowrap', numeric(value) && 'text-right')}>
                    {value}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="shrink-0 px-4 py-2 text-xs text-muted-foreground">
        {total.toLocaleString('en-US')} rows, {header.length} columns
      </p>
    </>
  )
}

/** One open file. `comment` shows a comment being written on a range of lines. */
export function FileReader({
  file,
  initialShowChanges = false,
  initialSource = false,
  comment
}: {
  file: ReaderFileView
  initialShowChanges?: boolean
  initialSource?: boolean
  comment?: { from: number; to: number; text: string }
}) {
  const [showChanges, setShowChanges] = useState(initialShowChanges)
  const [source, setSource] = useState(initialSource)
  const [draft, setDraft] = useState(comment)
  const lines =
    file.kind === 'code' ? (showChanges ? file.lines : file.lines.filter((line) => line.change !== 'removed')) : []
  return (
    <div data-slot="file-reader" className="flex min-h-0 flex-1 flex-col bg-editor-surface text-foreground">
      <ReaderHeader file={file} showChanges={showChanges} onShowChanges={setShowChanges}>
        {file.kind === 'markdown' ? (
          <ToggleGroup
            type="single"
            size="sm"
            aria-label="Show as"
            value={source ? 'source' : 'read'}
            onValueChange={(value) => value && setSource(value === 'source')}
          >
            <ToggleGroupItem value="read">Read</ToggleGroupItem>
            <ToggleGroupItem value="source">Source</ToggleGroupItem>
          </ToggleGroup>
        ) : null}
      </ReaderHeader>
      {file.kind === 'pages' ? (
        <PagesBody pages={file.pages} total={file.total} />
      ) : file.kind === 'table' ? (
        <TableBody header={file.header} rows={file.rows} total={file.total} />
      ) : file.kind === 'image' ? (
        <div className="flex min-h-0 flex-1 flex-col bg-inset">
          <div className="flex min-h-0 flex-1 items-center justify-center p-6">{file.picture}</div>
          <p className="shrink-0 px-4 py-2 text-center text-xs text-muted-foreground tabular-nums">{file.detail}</p>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-auto">
          {file.kind === 'markdown' && !source ? (
            <MarkdownBody text={file.text} />
          ) : (
            <ReaderCode
              language={languageOf(file.path)}
              lines={
                file.kind === 'markdown' ? file.text.split('\n').map((text, i) => ({ text, number: i + 1 })) : lines
              }
              tinted={showChanges}
              marked={draft}
              onComment={(line) => setDraft({ from: line, to: line, text: '' })}
              commentAfter={
                draft && {
                  line: draft.to,
                  editor: <LineComment key={draft.from} {...draft} onClose={() => setDraft(undefined)} />
                }
              }
            />
          )}
        </div>
      )}
    </div>
  )
}

/** Written where the lines are, then attached to the message. No dialog, and no side to choose. */
function LineComment({ from, to, text, onClose }: { from: number; to: number; text: string; onClose: () => void }) {
  return (
    <div className="surface-floating flex flex-col gap-1 rounded-lg p-2">
      <textarea
        aria-label="Comment"
        placeholder="Ask for a change or leave a note"
        rows={2}
        defaultValue={text}
        className="w-full resize-none rounded-md bg-transparent px-1.5 py-1 text-row focus-ring placeholder:text-muted-foreground"
      />
      <div className="flex items-center gap-1">
        <span className="min-w-0 flex-1 px-1.5 text-xs text-muted-foreground tabular-nums">
          {from === to ? `Line ${from}` : `Lines ${from}–${to}`}
        </span>
        <Button size="xs" variant="ghost" onClick={onClose}>
          Cancel
        </Button>
        <Button size="xs" onClick={onClose}>
          Add to message
        </Button>
      </div>
    </div>
  )
}
