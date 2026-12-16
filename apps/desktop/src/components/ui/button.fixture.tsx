import { SendButton } from '@/components/composer/send-button'
import { PlusIcon } from './icons'
import { defineFixture } from '@/fixtures/define-fixture'
import { Button } from './button'
import { PendingIcon } from './pending-icon'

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
      {/* The composer's own Send and Stop, as the card draws them. */}
      <SendButton turn="idle" hasDraft sendMode="send" modifierHeld={false} onSend={() => {}} onStop={() => {}} />
      <SendButton
        turn="working"
        hasDraft={false}
        sendMode="queue"
        modifierHeld={false}
        onSend={() => {}}
        onStop={() => {}}
      />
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
        <PendingIcon />
        Updating
      </Button>
    </div>
  )
})
