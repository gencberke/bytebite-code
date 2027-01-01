// APPROVED (D-113, by the owner 2027-01-02): side panel tabs that stay few and easy to manage. The
// native app has them. The Tauri app keeps the earlier strip.
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { fileGlyph, fileSuffix } from '@/components/files-panel/file-glyph'
import { Button } from '@/components/ui/button'
import { Command, CommandEmpty, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger
} from '@/components/ui/context-menu'
import { IconButton } from '@/components/ui/icon-button'
import { ChatsIcon, ChevronDownMdIcon, FoldersIcon, PlusIcon, RobotIcon, XIcon } from '@/components/ui/icons'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'

export type DraftTool = 'files' | 'subagents' | 'side-chat'
/** `preview`: the next file that opens takes this tab, until the user keeps it. */
export type DraftFile = { path: string; preview?: boolean }

const tools = {
  files: { title: 'Files', Icon: FoldersIcon },
  subagents: { title: 'Subagents', Icon: RobotIcon },
  'side-chat': { title: 'Side chat', Icon: ChatsIcon }
}
const nameOf = (path: string) => path.slice(path.lastIndexOf('/') + 1)
const folderOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))
const ignore = () => undefined

type PanelTabsDraftProps = {
  openTools?: DraftTool[]
  files: DraftFile[]
  current: string
  /** Opens the list of open files, for a still picture. */
  initialListOpen?: boolean
  /** Opens the menu of this file's tab, for a still picture. */
  initialMenuOn?: string
  children?: (current: string) => ReactNode
}

export function PanelTabsDraft({
  openTools = ['files'],
  files: initialFiles,
  current: initial,
  initialListOpen = false,
  initialMenuOn,
  children
}: PanelTabsDraftProps) {
  const [files, setFiles] = useState(initialFiles)
  const [current, setCurrent] = useState(initial)
  const [listOpen, setListOpen] = useState(initialListOpen)
  const strip = useRef<HTMLElement>(null)
  // Which edges hide tabs: a cut tab fades, as it does today.
  const [hidden, setHidden] = useState({ start: false, end: false })
  useEffect(() => {
    const nav = strip.current
    if (!nav) return
    const measure = () =>
      setHidden({
        start: nav.scrollLeft > 1,
        end: nav.scrollLeft + nav.clientWidth < nav.scrollWidth - 1
      })
    const observer = new ResizeObserver(() => {
      nav.querySelector('[data-current]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
      measure()
    })
    observer.observe(nav)
    nav.addEventListener('scroll', measure, { passive: true })
    return () => {
      observer.disconnect()
      nav.removeEventListener('scroll', measure)
    }
  }, [files, current])
  const keep = (path: string) => setFiles((open) => open.map((file) => (file.path === path ? { path } : file)))
  const retain = (stays: (file: DraftFile, index: number) => boolean) => {
    const index = files.findIndex((file) => file.path === current)
    const rest = files.filter(stays)
    setFiles(rest)
    if (index >= 0 && !rest.some((file) => file.path === current)) {
      setCurrent((rest[index] ?? rest.at(-1))?.path ?? openTools[0] ?? 'files')
    }
  }
  const close = (path: string) => retain((file) => file.path !== path)
  const move = (from: number, to: number) =>
    setFiles((open) => {
      const next = [...open]
      const [moved] = next.splice(from, 1)
      if (moved) next.splice(to, 0, moved)
      return next
    })
  return (
    <div data-slot="panel-tabs" className="flex min-h-0 flex-1 flex-col">
      <header className="flex h-bar shrink-0 select-none items-center gap-1 pr-1.5 pl-1">
        <div role="group" aria-label="Panel tools" className="flex shrink-0 items-center gap-0.5">
          {openTools.map((tool) => {
            const { title, Icon } = tools[tool]
            return (
              <IconButton
                key={tool}
                size="sm"
                label={title}
                aria-current={current === tool ? 'page' : undefined}
                onClick={() => setCurrent(tool)}
                className={cn(current === tool ? 'bg-inset text-foreground' : 'text-muted-foreground')}
              >
                <Icon />
              </IconButton>
            )
          })}
        </div>
        <nav
          ref={strip}
          aria-label="Open files"
          className={cn(
            'ml-1 flex min-w-0 items-center gap-0.5 self-stretch overflow-x-auto',
            hidden.start && 'mask-l-from-90%',
            hidden.end && 'mask-r-from-90%'
          )}
        >
          {files.map((file, index) => (
            <FileTab
              key={file.path}
              file={file}
              current={file.path === current}
              duplicate={files.some((other) => other !== file && nameOf(other.path) === nameOf(file.path))}
              initialMenuOpen={initialMenuOn === file.path}
              onSelect={() => setCurrent(file.path)}
              onKeep={() => keep(file.path)}
              onClose={() => close(file.path)}
              onCloseOthers={files.length > 1 ? () => retain((other) => other.path === file.path) : undefined}
              onCloseRight={index < files.length - 1 ? () => retain((_, at) => at <= index) : undefined}
              onCloseAll={() => retain(() => false)}
              onMoveLeft={index > 0 ? () => move(index, index - 1) : undefined}
              onMoveRight={index < files.length - 1 ? () => move(index, index + 1) : undefined}
            />
          ))}
        </nav>
        <IconButton size="sm" label="New tab" onClick={ignore} className="shrink-0 text-muted-foreground">
          <PlusIcon />
        </IconButton>
        <div className="min-w-1 flex-1 self-stretch" />
        {files.length > 0 && (
          <Popover open={listOpen} onOpenChange={setListOpen}>
            <PopoverTrigger asChild>
              <Button
                variant="ghost"
                size="sm"
                aria-label={`Open files, ${files.length}`}
                className="shrink-0 gap-0.5 px-1.5 text-muted-foreground tabular-nums"
              >
                {files.length}
                <ChevronDownMdIcon />
              </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-76 p-0">
              <OpenFiles
                files={files}
                current={current}
                onSelect={(path) => {
                  setCurrent(path)
                  setListOpen(false)
                }}
                onClose={close}
                onCloseAll={() => retain(() => false)}
              />
            </PopoverContent>
          </Popover>
        )}
        <IconButton size="sm" label="Close side panel" onClick={ignore} className="shrink-0 text-muted-foreground">
          <XIcon />
        </IconButton>
      </header>
      {children?.(current)}
    </div>
  )
}

function FileName({ path, preview }: { path: string; preview?: boolean }) {
  const name = nameOf(path)
  const suffix = fileSuffix(name)
  return (
    <span className={cn('flex min-w-0', preview && 'italic')}>
      <span className="truncate">{suffix ? name.slice(0, -suffix.length) : name}</span>
      {suffix && <span className="shrink-0">{suffix}</span>}
    </span>
  )
}

function FileTab({
  file,
  current,
  duplicate,
  initialMenuOpen,
  onSelect,
  onKeep,
  onClose,
  onCloseOthers,
  onCloseRight,
  onCloseAll,
  onMoveLeft,
  onMoveRight
}: {
  file: DraftFile
  current: boolean
  duplicate: boolean
  initialMenuOpen: boolean
  onSelect: () => void
  onKeep: () => void
  onClose: () => void
  onCloseOthers?: () => void
  onCloseRight?: () => void
  onCloseAll: () => void
  onMoveLeft?: () => void
  onMoveRight?: () => void
}) {
  const element = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!initialMenuOpen) return
    // A capture hides the gallery's list and reports a resize, which moves the tab: open after that.
    const open = () => {
      clearTimeout(timer)
      window.removeEventListener('resize', open)
      const box = element.current?.getBoundingClientRect()
      if (!box) return
      const at = { clientX: box.left + 24, clientY: box.bottom - 2 }
      element.current?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, ...at }))
    }
    const timer = setTimeout(open, 400)
    window.addEventListener('resize', open)
    return () => {
      clearTimeout(timer)
      window.removeEventListener('resize', open)
    }
  }, [initialMenuOpen])
  const Glyph = fileGlyph(nameOf(file.path))
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div
          ref={element}
          data-slot="panel-tab"
          data-current={current ? 'true' : undefined}
          onAuxClick={(event) => {
            if (event.button === 1) onClose()
          }}
          className={cn(
            'group/tab relative flex h-control-sm items-center rounded-md transition-control',
            current
              ? 'max-w-full shrink-0 bg-inset text-foreground'
              : 'min-w-24 shrink text-muted-foreground can-hover:hover:bg-accent can-hover:hover:text-foreground'
          )}
        >
          <RowButton
            variant="quiet"
            aria-current={current ? 'page' : undefined}
            aria-label={file.preview ? `${nameOf(file.path)}, preview` : nameOf(file.path)}
            title={file.preview ? `${file.path}\nDouble-click to keep open` : file.path}
            onClick={onSelect}
            onDoubleClick={onKeep}
            className={cn('h-full w-auto max-w-44 flex-1 gap-1.5 pl-2 text-row', current ? 'pr-6' : 'pr-2')}
          >
            <Glyph className="size-3.5 shrink-0 text-muted-foreground" />
            <span className={cn('truncate', file.preview && 'italic')}>{nameOf(file.path)}</span>
            {duplicate && (
              <span className="max-w-14 shrink-0 truncate text-xs text-muted-foreground">
                {nameOf(folderOf(file.path))}
              </span>
            )}
          </RowButton>
          <IconButton
            size="2xs"
            label={`Close ${nameOf(file.path)}`}
            tooltip="Close tab"
            onClick={onClose}
            className={cn(
              'absolute right-1',
              // Another tab's name runs under its button.
              !current &&
                'bg-panel can-hover:opacity-0 can-hover:group-hover/tab:opacity-100 can-hover:group-focus-within/tab:opacity-100'
            )}
          >
            <XIcon />
          </IconButton>
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent className="min-w-48">
        {file.preview && (
          <>
            <ContextMenuItem onSelect={onKeep}>Keep open</ContextMenuItem>
            <ContextMenuSeparator />
          </>
        )}
        <ContextMenuItem onSelect={onClose}>Close</ContextMenuItem>
        <ContextMenuItem disabled={!onCloseOthers} onSelect={onCloseOthers}>
          Close others
        </ContextMenuItem>
        <ContextMenuItem disabled={!onCloseRight} onSelect={onCloseRight}>
          Close to the right
        </ContextMenuItem>
        <ContextMenuItem onSelect={onCloseAll}>Close all files</ContextMenuItem>
        <ContextMenuSeparator />
        <ContextMenuItem disabled={!onMoveLeft} onSelect={onMoveLeft}>
          Move left
        </ContextMenuItem>
        <ContextMenuItem disabled={!onMoveRight} onSelect={onMoveRight}>
          Move right
        </ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  )
}

function OpenFiles({
  files,
  current,
  onSelect,
  onClose,
  onCloseAll
}: {
  files: DraftFile[]
  current: string
  onSelect: (path: string) => void
  onClose: (path: string) => void
  onCloseAll: () => void
}) {
  return (
    <Command defaultValue={current} className="bg-transparent">
      <CommandInput placeholder="Search open files" />
      <CommandList>
        <CommandEmpty>No open file matches.</CommandEmpty>
        {files.map((file) => {
          const Glyph = fileGlyph(nameOf(file.path))
          return (
            <CommandItem
              key={file.path}
              value={file.path}
              aria-current={file.path === current ? 'page' : undefined}
              onSelect={() => onSelect(file.path)}
              className="group/open pr-1"
            >
              <Glyph className="size-3.5 shrink-0 text-muted-foreground" />
              <span className="flex min-w-0 flex-1 items-baseline gap-2">
                <span className="flex max-w-44 shrink-0">
                  <FileName path={file.path} preview={file.preview} />
                </span>
                {/* The end of a path tells files apart, so its start is cut. */}
                <span dir="rtl" className="min-w-0 truncate text-left text-xs text-muted-foreground">
                  <bdi>{folderOf(file.path)}</bdi>
                </span>
              </span>
              <IconButton
                size="2xs"
                label={`Close ${nameOf(file.path)}`}
                tooltip="Close tab"
                onClick={(event) => {
                  event.stopPropagation()
                  onClose(file.path)
                }}
                className="shrink-0 text-muted-foreground"
              >
                <XIcon />
              </IconButton>
            </CommandItem>
          )
        })}
      </CommandList>
      <div className="border-t p-1">
        <RowButton variant="menu" onClick={onCloseAll}>
          Close all files
        </RowButton>
      </div>
    </Command>
  )
}
