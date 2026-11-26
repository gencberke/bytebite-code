// Design (pending, GEN-271, plan step 8): the app icon as the hammerhead in characters
// (scripts/icon-compositions.mjs), bright ink in faint water, in today's pose and four of
// ByteBite's poses beside the Solid icon. The owner keeps today's icon or picks a pose; a chosen
// icon has its characters turned into outlines for the icon's layers and is checked once in the
// real Dock.
import { useId } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import {
  type Appearance,
  appearanceNames,
  IconAppearanceSheet,
  LayeredIcon,
  looks,
  tileBox
} from '@/fixtures/macos-icon-appearances'
import { hammerheadLayers } from './hammerhead-sketches'
import { iconCompositions } from './icon-compositions'

type Pose = keyof typeof iconCompositions

/** The tile's width in canvas units, and a mono character's advance for its size. */
const TILE = 824
const ADVANCE = 0.6

/** A pose in characters on its tile, painted as `appearance` paints it. */
function CharacterIcon({ pose, appearance, size }: { pose: Pose; appearance: Appearance; size: number }) {
  const id = useId()
  const look = looks[appearance]
  const { cols, top, rows, water } = iconCompositions[pose]
  const cell = TILE / cols
  return (
    <div className="relative shrink-0" style={{ width: size, height: size }}>
      <div className="absolute" style={{ ...tileBox(size), ...look.tile }} />
      <svg
        viewBox="0 0 1024 1024"
        className="absolute inset-0 font-mono"
        width={size}
        height={size}
        role="img"
        aria-label={`ByteBite Code icon in characters, ${appearanceNames[appearance]}`}
      >
        <defs>
          <clipPath id={`${id}-clip`}>
            <rect x={100} y={100} width={824} height={824} rx={185} />
          </clipPath>
          <linearGradient id={`${id}-fill`} gradientUnits="userSpaceOnUse" x1="0" y1="100" x2="0" y2="924">
            <stop offset="0%" stopColor={look.top} />
            <stop offset="100%" stopColor={look.bottom} />
          </linearGradient>
          {look.shadow ? (
            <filter id={`${id}-shadow`} x="-20%" y="-20%" width="140%" height="140%">
              <feDropShadow dx="0" dy="10" stdDeviation="10" floodColor={look.shadow} />
            </filter>
          ) : null}
        </defs>
        <g
          clipPath={`url(#${id}-clip)`}
          fill={`url(#${id}-fill)`}
          filter={look.shadow ? `url(#${id}-shadow)` : undefined}
          fontSize={cell / ADVANCE}
          fontWeight={700}
        >
          {water.map((row, index) => (
            <text
              key={`water-${index}`}
              x={100}
              y={top + (index + 0.78) * cell * 2}
              textLength={TILE}
              lengthAdjust="spacingAndGlyphs"
              xmlSpace="preserve"
              fillOpacity={0.2}
              fontWeight={400}
            >
              {row}
            </text>
          ))}
          {rows.map((row, index) => (
            <text
              key={index}
              // Characters carry little ink; a stroke of the same paint makes the animal read as one
              // bright shape at Dock sizes while its characters still show up close.
              stroke={`url(#${id}-fill)`}
              strokeWidth={cell * 0.08}
              strokeLinejoin="round"
              x={100}
              y={top + (index + 0.78) * cell * 2}
              textLength={TILE}
              lengthAdjust="spacingAndGlyphs"
              xmlSpace="preserve"
            >
              {row}
            </text>
          ))}
        </g>
      </svg>
    </div>
  )
}

const candidates = [
  {
    name: 'Solid (today)',
    icon: (appearance: Appearance, size: number) => (
      <LayeredIcon layers={hammerheadLayers} appearance={appearance} size={size} />
    )
  },
  ...(Object.keys(iconCompositions) as Pose[]).map((pose) => ({
    name: iconCompositions[pose].label,
    icon: (appearance: Appearance, size: number) => <CharacterIcon pose={pose} appearance={appearance} size={size} />
  }))
]

const appearances = ['default', 'clearDark', 'tinted'] as const

/** Every candidate side by side in three appearances, at 128, 64 and 32 px. */
export const sideBySide = defineFixture({
  render: () => (
    <div className="flex w-max flex-col gap-6 bg-chat-canvas p-8 text-chat-foreground">
      {appearances.map((appearance) => (
        <section key={appearance} className="flex flex-col gap-3">
          <h3 className="text-xs text-chat-foreground-faint">{appearanceNames[appearance]}</h3>
          <div className="grid grid-cols-3 gap-x-8 gap-y-4">
            {candidates.map(({ name, icon }) => (
              <figure key={name} className="flex flex-col items-center gap-2">
                <div className="flex items-end gap-3">
                  {icon(appearance, 128)}
                  {icon(appearance, 64)}
                  {icon(appearance, 32)}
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

/** Rise, which reads most plainly as a hammerhead at Dock sizes, in the Dock and every appearance. */
export const riseInTheDock = defineFixture({
  render: () => (
    <IconAppearanceSheet
      icon={(appearance, size) => <CharacterIcon pose="rise" appearance={appearance} size={size} />}
    />
  )
})
