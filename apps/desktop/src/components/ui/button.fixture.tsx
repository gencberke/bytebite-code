import { ArrowUpIcon, PlusIcon, StopIcon } from './icons'
import { defineFixture } from '@/fixtures/define-fixture'
import { Button } from './button'
import { Spinner } from './spinner'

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
        <ArrowUpIcon />
      </Button>
      <Button size="icon-sm" variant="secondary" className="rounded-full" aria-label="Stop">
        <StopIcon className="size-5" />
      </Button>
      <Button size="icon-sm" variant="ghost" aria-label="Attach file">
        <PlusIcon />
      </Button>
      <Button size="icon-xs" variant="ghost" aria-label="Attach file">
        <PlusIcon />
      </Button>
    </div>
  )
})

export const disabledAndBusy = defineFixture({
  render: () => (
    <div className="flex items-center gap-2">
      <Button disabled>Disabled</Button>
      <Button disabled>
        <Spinner />
        Updating
      </Button>
    </div>
  )
})
