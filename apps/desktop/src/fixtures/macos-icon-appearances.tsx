// The macOS 26 icon appearances and a Dock like the owner's (Clear, dark), simulated so an icon's
// foreground can be judged in a fixture. macOS renders Clear and Tinted itself from the icon's
// layers; this approximates that and proves nothing about the real Dock.
import { FolderIcon, GridIcon, type IconComponent, PulseIcon, SparklesIcon, TerminalIcon } from '@/components/ui/icons'
import { useId, type CSSProperties, type ReactNode } from 'react'

export type Appearance = 'default' | 'dark' | 'clearDark' | 'clearLight' | 'tinted'

export const appearanceNames: Record<Appearance, string> = {
  default: 'Default',
  dark: 'Dark',
  clearDark: 'Clear · dark (yours)',
  clearLight: 'Clear · light',
  tinted: 'Tinted · dark, blue'
}

/**
 * An icon asset color or a color of the simulated macOS desktop around it: these are not app UI,
 * so they do not come from the theme tokens.
 */
// ui-check-ignore raw-color: icon asset and simulated desktop colors, not app UI
const c = (l: number, chroma = 0, hue = 0, alpha = 1) => `oklch(${l} ${chroma} ${hue} / ${alpha})`

/** How each appearance paints the tile and the icon's foreground. */
export const looks: Record<Appearance, { tile: CSSProperties; top: string; bottom: string; shadow?: string }> = {
  default: {
    tile: { background: `radial-gradient(circle at 30% 10%, ${c(0.3, 0, 0)}, ${c(0.17, 0, 0)} 95%)` },
    top: c(0.99, 0, 0),
    bottom: c(0.95, 0, 0)
  },
  dark: {
    tile: { background: `radial-gradient(circle at 30% 10%, ${c(0.22, 0, 0)}, ${c(0.11, 0, 0)} 95%)` },
    top: c(0.93, 0, 0),
    bottom: c(0.78, 0, 0)
  },
  // A dark frosted glass tile; the foreground as light glass with a soft shadow beneath.
  clearDark: {
    tile: {
      background: `linear-gradient(160deg, ${c(0.42, 0.01, 240, 0.5)}, ${c(0.2, 0.01, 240, 0.55)})`,
      backdropFilter: 'blur(14px) saturate(1.3)',
      boxShadow: `inset 0 1px 0 ${c(1, 0, 0, 0.28)}, inset 0 0 0 1px ${c(1, 0, 0, 0.1)}, inset 0 -1px 0 ${c(0, 0, 0, 0.25)}`
    },
    top: c(0.96, 0.003, 240),
    bottom: c(0.76, 0.006, 240),
    shadow: c(0, 0, 0, 0.45)
  },
  clearLight: {
    tile: {
      background: `linear-gradient(160deg, ${c(1, 0, 0, 0.5)}, ${c(0.9, 0.01, 240, 0.32)})`,
      backdropFilter: 'blur(14px) saturate(1.3)',
      boxShadow: `inset 0 1px 0 ${c(1, 0, 0, 0.7)}, inset 0 0 0 1px ${c(1, 0, 0, 0.25)}`
    },
    top: c(1, 0, 0),
    bottom: c(0.9, 0.005, 240),
    shadow: c(0.25, 0.02, 240, 0.35)
  },
  tinted: {
    tile: { background: `radial-gradient(circle at 30% 10%, ${c(0.3, 0.06, 250)}, ${c(0.15, 0.04, 255)} 95%)` },
    top: c(0.9, 0.06, 245),
    bottom: c(0.7, 0.11, 250)
  }
}

/** The macOS icon grid: an 824 unit rounded square centered in the 1024 canvas. */
const TILE = { inset: 100 / 1024, size: 824 / 1024, radius: 185 / 1024 }

export function tileBox(size: number): CSSProperties {
  return {
    left: size * TILE.inset,
    top: size * TILE.inset,
    width: size * TILE.size,
    height: size * TILE.size,
    borderRadius: size * TILE.radius
  }
}

/** Another app as macOS draws it in Clear dark: a light glyph on dark glass. */
function ClearApp({ icon: Icon, size }: { icon: IconComponent; size: number }) {
  return (
    <div className="relative shrink-0" style={{ width: size, height: size }}>
      <div className="absolute flex items-center justify-center" style={{ ...tileBox(size), ...looks.clearDark.tile }}>
        <Icon style={{ width: size * 0.42, height: size * 0.42, color: c(0.9, 0.004, 240) }} />
      </div>
    </div>
  )
}

/** A cloudy dark wallpaper like the owner's, so the glass has something to blur. */
const wallpaper: CSSProperties = {
  background: [
    `radial-gradient(ellipse 30% 40% at 18% 30%, ${c(0.62, 0.015, 240, 0.8)}, transparent 70%)`,
    `radial-gradient(ellipse 35% 30% at 62% 25%, ${c(0.55, 0.02, 235, 0.7)}, transparent 70%)`,
    `radial-gradient(ellipse 25% 35% at 82% 70%, ${c(0.6, 0.015, 240, 0.7)}, transparent 70%)`,
    `radial-gradient(ellipse 30% 25% at 40% 80%, ${c(0.5, 0.02, 240, 0.7)}, transparent 70%)`,
    `linear-gradient(170deg, ${c(0.32, 0.03, 245)}, ${c(0.2, 0.03, 250)})`
  ].join(', ')
}

function Wallpaper({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <div className={className} style={wallpaper}>
      {children}
    </div>
  )
}

function Dock({ size, icon }: { size: number; icon: RenderIcon }) {
  const neighbours = [TerminalIcon, PulseIcon, GridIcon]
  return (
    <Wallpaper className="flex justify-center rounded-xl px-6 pt-16 pb-3">
      <div
        className="flex items-end gap-1 rounded-xl px-2 py-1.5"
        style={{
          background: c(1, 0, 0, 0.07),
          backdropFilter: 'blur(24px) saturate(1.4)',
          boxShadow: `inset 0 0 0 1px ${c(1, 0, 0, 0.16)}, inset 0 1px 0 ${c(1, 0, 0, 0.2)}`
        }}
      >
        <ClearApp icon={SparklesIcon} size={size} />
        {icon('clearDark', size)}
        {neighbours.map((icon) => (
          <ClearApp key={icon.displayName} icon={icon} size={size} />
        ))}
        <ClearApp icon={FolderIcon} size={size} />
      </div>
    </Wallpaper>
  )
}

function Label({ children }: { children: ReactNode }) {
  return <h3 className="text-xs text-chat-foreground-faint">{children}</h3>
}

const appearances = Object.keys(appearanceNames) as Appearance[]

/** Draws the icon under judgment in one appearance, in a square of `size` pixels. */
type RenderIcon = (appearance: Appearance, size: number) => ReactNode

/**
 * An app icon judged the way macOS shows it: in a Dock like the owner's, then in every icon
 * appearance at three sizes.
 */
export function IconAppearanceSheet({ icon }: { icon: RenderIcon }) {
  return (
    <div className="flex w-240 flex-col gap-8 bg-chat-canvas p-8 text-chat-foreground">
      <section className="flex flex-col gap-3">
        <Label>Your Dock · Clear, dark · at 64 and 48 px</Label>
        <Dock size={64} icon={icon} />
        <Dock size={48} icon={icon} />
      </section>
      <section className="flex flex-col gap-3">
        <Label>Every appearance · 160 px, then 64 and 32</Label>
        <Wallpaper className="grid grid-cols-5 gap-4 rounded-xl p-6">
          {appearances.map((appearance) => (
            <div key={appearance} className="flex flex-col items-center gap-3">
              {icon(appearance, 160)}
              <div className="flex items-end gap-3">
                {icon(appearance, 64)}
                {icon(appearance, 32)}
              </div>
              <p className="text-xs" style={{ color: c(0.92, 0, 0) }}>
                {appearanceNames[appearance]}
              </p>
            </div>
          ))}
        </Wallpaper>
      </section>
    </div>
  )
}

/** An icon's foreground layer: its parts, and its head with the eyes as even-odd holes. */
export type IconLayers = { readonly parts: readonly string[]; readonly head: string }

/** A layered hammerhead icon on its tile, painted as `appearance` paints it. */
export function LayeredIcon({
  layers,
  appearance,
  size
}: {
  layers: IconLayers
  appearance: Appearance
  size: number
}) {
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
            {layers.parts.map((part) => (
              <path key={part.slice(0, 24)} d={part} />
            ))}
            {/* The eyes are holes in the foreground layer: the tile shows through them. */}
            <path d={layers.head} fillRule="evenodd" />
          </g>
        </g>
      </svg>
    </div>
  )
}
