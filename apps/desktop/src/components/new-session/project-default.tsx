import { useState } from 'react'
import { Button } from '@/components/ui/button'

type Choice = { instance: string; model: string }

export function ProjectDefault({
  saved,
  current,
  onSave
}: {
  saved?: Choice
  current?: Choice
  onSave(choice?: Choice): boolean
}) {
  const [choice, setChoice] = useState(saved)
  const matches = choice && choice.instance === current?.instance && choice.model === current.model
  const update = (value?: Choice) => {
    if (onSave(value)) setChoice(value)
  }
  return (
    <>
      {current && !matches ? (
        <Button size="xs" variant="ghost" onClick={() => update(current)}>
          {choice ? 'Replace project default' : 'Set as project default'}
        </Button>
      ) : null}
      {choice ? (
        <Button size="xs" variant="ghost" title={choice.model} onClick={() => update()}>
          Clear project default
        </Button>
      ) : null}
    </>
  )
}
