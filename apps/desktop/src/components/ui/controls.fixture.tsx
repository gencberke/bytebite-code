import { ChatIcon, ChevronDownMdIcon, CopyIcon, FileDocumentIcon, FolderIcon, PencilIcon, PlusIcon, TextWrapIcon, TrashIcon } from './icons'
import { Fragment, type ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { Button } from './button'
import { Checkbox } from './checkbox'
import { Field } from './field'
import { IconButton } from './icon-button'
import { Input } from './input'
import { Kbd } from './kbd'
import { NativeSelect } from './native-select'
import { RowButton } from './row-button'
import { PendingIcon } from './pending-icon'
import { Switch } from './switch'
import { ToggleGroup, ToggleGroupItem } from './toggle-group'

/*
 * The system on one page: the pictures behind STYLEGUIDE's Controls, States and Surfaces.
 * A new control is right when it could be dropped into one of these rows unnoticed.
 */

const steps = [
  { token: 'control-lg', height: 36, button: 'lg', icon: 'lg', role: 'The one prominent action of a surface' },
  { token: 'control-md', height: 32, button: 'default', icon: 'md', role: 'Standalone actions, forms, sidebar rows' },
  {
    token: 'control-sm',
    height: 28,
    button: 'sm',
    icon: 'sm',
    role: 'Toolbars, headers, menu items, transcript lines'
  },
  { token: 'control-xs', height: 24, button: 'xs', icon: 'xs', role: "Inside a dense row, or a block's own header" },
  { token: 'control-2xs', height: 20, button: '2xs', icon: '2xs', role: 'Inline with a line of text; the status bar' }
] as const

function Caption({ children }: { children: ReactNode }) {
  return <p className="text-xs text-muted-foreground">{children}</p>
}

function Sample({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section className="flex min-w-0 flex-col gap-2">
      <h3 className="text-label text-muted-foreground">{label}</h3>
      {children}
    </section>
  )
}

export const controlScale = defineFixture({
  width: 760,
  render: () => (
    <div className="grid grid-cols-[auto_auto_1fr] items-center gap-x-6 gap-y-3">
      {steps.map((step) => (
        <Fragment key={step.token}>
          <p className="flex items-baseline gap-2">
            <code className="font-mono text-xs">{step.token}</code>
            <span className="text-xs text-muted-foreground tabular-nums">{step.height}px</span>
          </p>
          <div className="flex items-center gap-2">
            <Button size={step.button}>Save</Button>
            <Button size={step.button} variant="outline">
              <FolderIcon />
              Open
            </Button>
            <Button size={step.button} variant="ghost">
              Cancel
            </Button>
            <IconButton size={step.icon} label="Add">
              <PlusIcon />
            </IconButton>
          </div>
          <Caption>{step.role}</Caption>
        </Fragment>
      ))}
    </div>
  )
})

export const controlStates = defineFixture({
  render: () => (
    <div className="grid grid-cols-[auto_auto] items-center gap-x-6 gap-y-3">
      <Caption>Rest</Caption>
      <div className="flex items-center gap-2">
        <Button variant="outline" size="sm">
          Open folder
        </Button>
        <Button variant="ghost" size="sm">
          Details
        </Button>
        <IconButton label="Copy">
          <CopyIcon />
        </IconButton>
      </div>
      <Caption>On</Caption>
      <div className="flex items-center gap-2">
        <Button variant="ghost" size="sm" aria-pressed="true">
          Plan
        </Button>
        <IconButton label="Do not wrap lines" aria-pressed="true">
          <TextWrapIcon />
        </IconButton>
      </div>
      <Caption>Open</Caption>
      <div className="flex items-center gap-2">
        <Button variant="outline" size="sm" data-state="open">
          Without a project
          <ChevronDownMdIcon />
        </Button>
        <Button variant="ghost" size="sm" data-state="open">
          Workspace write
          <ChevronDownMdIcon />
        </Button>
      </div>
      <Caption>Disabled</Caption>
      <div className="flex items-center gap-2">
        <Button size="sm" disabled>
          Save instance
        </Button>
        <Button variant="outline" size="sm" disabled>
          Open folder
        </Button>
        <IconButton label="Copy" disabled>
          <CopyIcon />
        </IconButton>
      </div>
      <Caption>Loading</Caption>
      <div className="flex items-center gap-2">
        <Button size="sm" disabled>
          <PendingIcon />
          Saving…
        </Button>
        <Button variant="outline" size="sm" disabled>
          <PendingIcon />
          Checking…
        </Button>
      </div>
    </div>
  )
})

export const fieldsAndChoices = defineFixture({
  width: 380,
  render: () => (
    <div className="flex flex-col gap-4">
      <Field label="Instance name">
        <Input aria-label="Instance name" placeholder="Work" />
      </Field>
      <Field label="Provider">
        <NativeSelect aria-label="Provider" defaultValue="codex">
          <option value="codex">Codex</option>
          <option value="claude">Claude Code</option>
        </NativeSelect>
      </Field>
      <Field label="Model">
        <NativeSelect aria-label="Model" defaultValue="none" disabled>
          <option value="none">Check the provider first</option>
        </NativeSelect>
      </Field>
      <div className="flex min-h-control-md items-center justify-between gap-4">
        <span className="text-sm">Notify when a session needs you</span>
        <Switch aria-label="Notify when a session needs you" defaultChecked />
      </div>
      <div className="flex min-h-control-md items-center justify-between gap-4">
        <span className="text-sm">Thinking</span>
        <ToggleGroup type="single" aria-label="Thinking" defaultValue="folded">
          <ToggleGroupItem value="hidden">Hidden</ToggleGroupItem>
          <ToggleGroupItem value="folded">Folded</ToggleGroupItem>
          <ToggleGroupItem value="open">Open</ToggleGroupItem>
        </ToggleGroup>
      </div>
      <label className="flex min-h-control-md items-center gap-2 text-sm">
        <Checkbox aria-label="Delete the worktree too" defaultChecked />
        Delete the worktree too
      </label>
    </div>
  )
})

export const rowsAndSurfaces = defineFixture({
  width: 760,
  render: () => (
    <div className="grid grid-cols-2 gap-6">
      <Sample label="surface-floating · menu rows">
        <div className="surface-floating p-1">
          <p className="menu-label">Session</p>
          <RowButton variant="menu">
            <PencilIcon />
            Rename
            <Kbd className="ml-auto">F2</Kbd>
          </RowButton>
          <RowButton variant="menu" data-state="open">
            <CopyIcon />
            Copy path
          </RowButton>
          <RowButton variant="menu" data-variant="destructive">
            <TrashIcon />
            Delete…
          </RowButton>
        </div>
      </Sample>
      <Sample label="surface-card · wash rows">
        <div className="surface-card flex flex-col gap-0.5 p-1.5">
          <RowButton className="h-control-sm px-2 text-row">
            <FileDocumentIcon className="size-4 text-muted-foreground" />
            README.md
          </RowButton>
          <RowButton current className="h-control-sm px-2 text-row">
            <FileDocumentIcon className="size-4 text-muted-foreground" />
            src/sidebar.tsx
          </RowButton>
          <RowButton disabled className="h-control-sm px-2 text-row">
            <FileDocumentIcon className="size-4 text-muted-foreground" />
            binary.bin
          </RowButton>
        </div>
      </Sample>
      <Sample label="sidebar-row · on the sidebar">
        <div className="flex flex-col gap-0.5 rounded-lg bg-sidebar p-1.5 text-sidebar-foreground">
          <RowButton variant="sidebar" className="h-control-md px-2 text-row">
            <ChatIcon className="size-4 text-muted-foreground" />
            Engine IPC sketch
          </RowButton>
          <RowButton variant="sidebar" current className="h-control-md px-2 text-row">
            <ChatIcon className="size-4 text-muted-foreground" />
            PTY backpressure test
          </RowButton>
        </div>
      </Sample>
      <Sample label="surface-inset · quiet rows">
        <div className="flex flex-col gap-1">
          <RowButton variant="quiet" className="h-control-sm text-row text-muted-foreground hover:text-foreground">
            <FileDocumentIcon className="size-4" />
            Read 2 files
          </RowButton>
          <pre className="surface-inset px-3 py-2 font-mono text-chat-code text-chat-code-foreground">
            cargo test -p engine backpressure
          </pre>
        </div>
      </Sample>
    </div>
  )
})
