import type { Element } from 'hast'
import {
  Children,
  cloneElement,
  isValidElement,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ComponentProps,
  type ReactNode
} from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowDownIcon, ArrowUpIcon, ChevronUpDownIcon } from '@/components/ui/icons'
import { ChatImageContext } from './chat-workspace-image'
import { ClipboardWriter } from './copy-button'
import { cellValue, compareValues, exportTable, tableRows, type TableFormat } from './chat-table-export'

type TableProps = { node: Element; children: ReactNode }
type Sort = { column: number; direction: 'ascending' | 'descending' }

// CanvasTable unmounts its actions during Find. MarkdownSource keeps the same
// parsed node until the source changes, so eviction also releases the saved sort.
const tableSort = new WeakMap<Element, Sort>()

function TableCopy({ rows }: { rows: () => Element[][] }) {
  const write = useContext(ClipboardWriter)
  const [message, setMessage] = useState('')
  useEffect(() => {
    if (!message) return
    const timer = window.setTimeout(() => setMessage(''), 2000)
    return () => window.clearTimeout(timer)
  }, [message])
  async function copy(format: TableFormat) {
    try {
      await write(exportTable(rows(), format))
      setMessage(`${format} copied`)
    } catch {
      setMessage('Copy failed')
    }
  }
  return (
    <>
      <span role="status" className="text-xs">
        {message}
      </span>
      {(['Markdown', 'CSV'] as const).map((format) => (
        <Button key={format} variant="ghost" size="xs" onClick={() => void copy(format)}>
          Copy as {format}
        </Button>
      ))}
    </>
  )
}

export function ChatTableActions({ node, children }: TableProps) {
  return (
    <div className="flex flex-wrap items-center justify-end text-chat-foreground-faint select-none">
      <div className="flex flex-wrap items-center justify-end transition-opacity motion-reduce:transition-none can-hover:opacity-0 can-hover:group-hover/table:opacity-100 can-hover:group-focus-within/table:opacity-100 has-[[role=status]:not(:empty)]:opacity-100">
        <TableCopy rows={() => tableRows(node)} />
      </div>
      <Dialog
        onOpenChange={(open) => {
          if (!open) tableSort.delete(node)
        }}
      >
        <DialogTrigger asChild>
          <Button variant="ghost" size="xs" aria-label="Expand table">
            Expand
          </Button>
        </DialogTrigger>
        <DialogContent
          aria-describedby={undefined}
          className="sm:max-w-[calc(100%-2rem)]"
          onKeyDown={(event) => event.stopPropagation()}
        >
          <ExpandedTable node={node}>{children}</ExpandedTable>
        </DialogContent>
      </Dialog>
    </div>
  )
}

function childrenOf(node: ReactNode) {
  return isValidElement<{ children?: ReactNode }>(node) ? Children.toArray(node.props.children) : []
}

// The GFM renderer emits a single header row and one body. Move whole React rows so
// sorting keeps inline links, code, image controls and their event handlers intact.
function ExpandedTable({ node, children }: TableProps) {
  // Opening a second view may subscribe to a thumbnail, but cannot request the file again.
  const images = useContext(ChatImageContext)
  const cachedImages = useMemo(() => images && { ...images, load: () => {} }, [images])
  const [sort, updateSort] = useState(() => tableSort.get(node))
  function setSort(next: Sort | undefined) {
    if (next) tableSort.set(node, next)
    else tableSort.delete(node)
    updateSort(next)
  }
  const [head, body] = Children.toArray(children)
  const header = childrenOf(childrenOf(head)[0])
  const bodyRows = childrenOf(body)
  const [columns = [], ...rows] = tableRows(node)
  const order = rows.map((cells, index) => {
    const cell = sort && cells[sort.column]
    return { index, cells, value: cell ? cellValue(cell).trim() : '' }
  })
  if (sort) {
    const sign = sort.direction === 'ascending' ? 1 : -1
    order.sort((a, b) => sign * compareValues(a.value, b.value))
  }

  return (
    <>
      <div className="flex flex-wrap items-center gap-1 pr-6 text-chat-foreground-faint">
        <DialogTitle className="mr-auto text-foreground">Table</DialogTitle>
        <TableCopy rows={() => [columns, ...order.map((row) => row.cells)]} />
        {sort && (
          <Button size="xs" variant="ghost" onClick={() => setSort(undefined)}>
            Reset order
          </Button>
        )}
      </div>
      <div
        role="region"
        aria-label="Expanded table"
        tabIndex={0}
        className="max-h-[calc(100dvh-10rem)] min-w-0 overflow-auto focus-ring-inset"
      >
        <ChatImageContext.Provider value={cachedImages}>
          <table className="w-full border-collapse text-chat-foreground tabular-nums [&_tr:last-child>td]:border-b-0">
            <thead className="sticky top-0 bg-popover">
              <tr>
                {header.map((cell, column) => {
                  if (!isValidElement<ComponentProps<'th'>>(cell) || rows.length < 2) return cell
                  const columnNode = columns[column]
                  const name = (columnNode && cellValue(columnNode)) || `column ${column + 1}`
                  const direction = sort?.column === column ? sort.direction : undefined
                  const Icon = direction === 'ascending' ? ArrowUpIcon : direction ? ArrowDownIcon : ChevronUpDownIcon
                  const next = direction === 'ascending' ? 'descending' : 'ascending'
                  return cloneElement(
                    cell,
                    { 'aria-sort': direction },
                    cell.props.children,
                    <IconButton
                      size="xs"
                      className="ml-1 align-middle text-chat-foreground-faint"
                      label={`Sort ${name} ${next}`}
                      onClick={() => setSort({ column, direction: next })}
                    >
                      <Icon />
                    </IconButton>
                  )
                })}
              </tr>
            </thead>
            <tbody>{order.map(({ index }) => bodyRows[index])}</tbody>
          </table>
        </ChatImageContext.Provider>
      </div>
    </>
  )
}
