import { useState } from 'react'
import { HeadlineLink } from '@/components/new-session/headline-link'
import { Popover, PopoverTrigger, PopoverContent } from '@/components/ui/popover'
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import { FolderIcon } from '@/components/ui/icons'

export type RemoteLocation = { id: string; folder: string; title: string; provider: string }
export function RemoteLaunchPicker({
  label,
  choices,
  onSelect,
  disabled
}: {
  label?: string
  choices: RemoteLocation[]
  onSelect(id: string): void
  disabled: boolean
}) {
  const [open, show] = useState(false)
  return (
    <Popover open={open} onOpenChange={show}>
      <PopoverTrigger asChild>
        <HeadlineLink data-slot="headline-project" disabled={disabled} aria-label="Choose project and session settings">
          {label || 'a project'}
        </HeadlineLink>
      </PopoverTrigger>
      <PopoverContent className="w-80 max-w-[calc(100vw-2rem)] p-0">
        <Command>
          <CommandInput placeholder="Find a project or session…" />
          <CommandList>
            <CommandEmpty>No matching sessions</CommandEmpty>
            <CommandGroup heading="Start with settings from">
              {choices.map((choice) => (
                <CommandItem
                  key={choice.id}
                  value={choice.id}
                  keywords={[choice.folder, choice.title, choice.provider]}
                  onSelect={() => {
                    show(false)
                    onSelect(choice.id)
                  }}
                >
                  <FolderIcon />
                  <span className="flex min-w-0 flex-1 flex-col">
                    <bdi className="truncate">{choice.folder}</bdi>
                    <span className="truncate text-xs text-muted-foreground">
                      {choice.provider} · <bdi>{choice.title}</bdi>
                    </span>
                  </span>
                </CommandItem>
              ))}
            </CommandGroup>
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  )
}
