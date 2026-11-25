// Design (approved 2026-11-21): the Solid hammerhead icon in each macOS 26 icon appearance, and in a Dock
// like the owner's (Clear, dark). macOS renders Clear and Tinted itself from the icon's layers;
// this approximates that so the foreground shape can be judged. Colors are the asset's own.
import { useId } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import {
  type Appearance,
  appearanceNames,
  IconAppearanceSheet,
  looks,
  tileBox
} from '@/fixtures/macos-icon-appearances'
import { hammerheadLayers } from './hammerhead-sketches'

function HammerheadIcon({ appearance, size }: { appearance: Appearance; size: number }) {
  const id = useId()
  const look = looks[appearance]
  return (
    <div className="relative shrink-0" style={{ width: size, height: size }}>
      <div className="absolute" style={{ ...tileBox(size), ...look.tile }} />
      <svg
        viewBox="0 0 1024 1024"
        className="absolute inset-0"
        width={size}
        height={size}
        role="img"
        aria-label={`ByteBite Code icon, ${appearanceNames[appearance]}`}
      >
        <defs>
          <clipPath id={`${id}-clip`}>
            <rect x={100} y={100} width={824} height={824} rx={185} />
          </clipPath>
          {/* One gradient across the tile, so the parts of the shark share it without seams. */}
          <linearGradient id={`${id}-fill`} gradientUnits="userSpaceOnUse" x1="0" y1="100" x2="0" y2="924">
            <stop offset="0%" stopColor={look.top} />
            <stop offset="100%" stopColor={look.bottom} />
          </linearGradient>
          {look.shadow ? (
            <filter id={`${id}-shadow`} x="-20%" y="-20%" width="140%" height="140%">
              <feDropShadow dx="0" dy="14" stdDeviation="16" floodColor={look.shadow} />
            </filter>
          ) : null}
        </defs>
        <g clipPath={`url(#${id}-clip)`}>
          <g fill={`url(#${id}-fill)`} filter={look.shadow ? `url(#${id}-shadow)` : undefined}>
            {hammerheadLayers.parts.map((part) => (
              <path key={part.slice(0, 24)} d={part} />
            ))}
            {/* The eyes are holes in the foreground layer: the tile shows through them. */}
            <path d={hammerheadLayers.head} fillRule="evenodd" />
          </g>
        </g>
      </svg>
    </div>
  )
}

export const appearancesInTheDock = defineFixture({
  render: () => (
    <IconAppearanceSheet icon={(appearance, size) => <HammerheadIcon appearance={appearance} size={size} />} />
  )
})
