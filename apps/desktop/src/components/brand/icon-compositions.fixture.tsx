// Design (pending, GEN-271, plan step 8): icon compositions beside today's Solid icon, from the same
// bold silhouette posed as ByteBite's Turn, Circle and Rise (scripts/icon-compositions.mjs). The
// owner keeps today's or picks one; a chosen icon is checked once in the real Dock.
import { defineFixture } from '@/fixtures/define-fixture'
import { appearanceNames, IconAppearanceSheet, type IconLayers, LayeredIcon } from '@/fixtures/macos-icon-appearances'
import { hammerheadLayers } from './hammerhead-sketches'
import { iconCompositions } from './icon-compositions'

const candidates: { name: string; layers: IconLayers }[] = [
  { name: 'Solid (today)', layers: hammerheadLayers },
  { name: 'Turn', layers: iconCompositions.turn },
  { name: 'Circle', layers: iconCompositions.circle },
  { name: 'Rise', layers: iconCompositions.rise }
]

const appearances = ['default', 'clearDark', 'tinted'] as const

/** All four side by side in three appearances, at 128, 64 and 32 px. */
export const sideBySide = defineFixture({
  render: () => (
    <div className="flex w-240 flex-col gap-6 bg-chat-canvas p-8 text-chat-foreground">
      {appearances.map((appearance) => (
        <section key={appearance} className="flex flex-col gap-3">
          <h3 className="text-xs text-chat-foreground-faint">{appearanceNames[appearance]}</h3>
          <div className="grid grid-cols-4 gap-4">
            {candidates.map(({ name, layers }) => (
              <figure key={name} className="flex flex-col items-center gap-2">
                <div className="flex items-end gap-3">
                  <LayeredIcon layers={layers} appearance={appearance} size={128} />
                  <LayeredIcon layers={layers} appearance={appearance} size={64} />
                  <LayeredIcon layers={layers} appearance={appearance} size={32} />
                </div>
                <figcaption className="text-xs text-chat-foreground-faint">{name}</figcaption>
              </figure>
            ))}
          </div>
        </section>
      ))}
    </div>
  )
})

export const turnInTheDock = defineFixture({
  render: () => (
    <IconAppearanceSheet
      icon={(appearance, size) => <LayeredIcon layers={iconCompositions.turn} appearance={appearance} size={size} />}
    />
  )
})

export const circleInTheDock = defineFixture({
  render: () => (
    <IconAppearanceSheet
      icon={(appearance, size) => <LayeredIcon layers={iconCompositions.circle} appearance={appearance} size={size} />}
    />
  )
})

export const riseInTheDock = defineFixture({
  render: () => (
    <IconAppearanceSheet
      icon={(appearance, size) => <LayeredIcon layers={iconCompositions.rise} appearance={appearance} size={size} />}
    />
  )
})
