import { useState } from 'react'
import { PinIcon, UnpinIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'

type Choice = { instance: string; model: string }

export function ProjectDefault({
  readSaved,
  current,
  onSave
}: {
  readSaved(): Choice | undefined
  current?: Choice
  onSave(choice?: Choice): boolean
}) {
  const [choice, setChoice] = useState(readSaved)
  const matches = choice && choice.instance === current?.instance && choice.model === current.model
  const update = (value?: Choice) => {
    if (onSave(value)) setChoice(value)
  }
  if (!choice && !current) return null
  const clear = matches || !current
  return (
    <div className="flex flex-col gap-1 border-t border-border p-1">
      <Button
        size="xs"
        variant="ghost"
        className="justify-start gap-2 text-muted-foreground hover:text-foreground"
        title={clear ? choice?.model : current?.model}
        onClick={() => update(clear ? undefined : current)}
      >
        {clear ? <UnpinIcon /> : <PinIcon />}
        {clear ? 'Clear project default' : choice ? 'Replace project default' : 'Set as project default'}
      </Button>
      {choice && !clear ? (
        <Button
          size="xs"
          variant="ghost"
          className="justify-start gap-2 text-muted-foreground hover:text-foreground"
          title={choice.model}
          onClick={() => update()}
        >
          <UnpinIcon /> Clear project default
        </Button>
      ) : null}
    </div>
  )
}
