import { ArrowUp, Loader2, Plus, Square } from 'lucide-react'
import { defineFixture } from '@/fixtures/define-fixture'
import { Button } from './button'

const variants = ['default', 'secondary', 'outline', 'ghost', 'link', 'destructive'] as const

export const variantsAtEachSize = defineFixture({
  render: () => (
    <div className="flex flex-col gap-3">
      {(['default', 'sm', 'xs'] as const).map((size) => (
        <div key={size} className="flex items-center gap-2">
          {variants.map((variant) => (
            <Button key={variant} variant={variant} size={size}>
              {variant}
            </Button>
          ))}
        </div>
      ))}
    </div>
  )
})

export const iconButtons = defineFixture({
  render: () => (
    <div className="flex items-center gap-2">
      <Button size="icon-sm" className="rounded-full" aria-label="Send">
        <ArrowUp />
      </Button>
      <Button size="icon-sm" variant="secondary" className="rounded-full" aria-label="Stop">
        <Square className="size-3.5 fill-current" />
      </Button>
      <Button size="icon-sm" variant="ghost" aria-label="Attach file">
        <Plus />
      </Button>
      <Button size="icon-xs" variant="ghost" aria-label="Attach file">
        <Plus />
      </Button>
    </div>
  )
})

export const disabledAndBusy = defineFixture({
  render: () => (
    <div className="flex items-center gap-2">
      <Button disabled>Disabled</Button>
      <Button disabled>
        <Loader2 className="size-4 animate-spin" />
        Updating
      </Button>
    </div>
  )
})
