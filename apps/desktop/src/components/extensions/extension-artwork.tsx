// Static monochrome drawings for the sample collections. All ink follows the window theme.
import { useId } from 'react'
import openai from '@/assets/provider-marks/openai.svg'
import github from '@/assets/extension-marks/github.svg'
import vercel from '@/assets/extension-marks/vercel.svg'
import cloudflare from '@/assets/extension-marks/cloudflare-color.svg'
import docker from '@/assets/extension-marks/docker.svg'
import sentry from '@/assets/extension-marks/sentry.svg'
import railway from '@/assets/extension-marks/railway.svg'
import notion from '@/assets/extension-marks/notion.svg'
import obsidian from '@/assets/extension-marks/obsidian-color.svg'
import firecrawl from '@/assets/extension-marks/firecrawl-color.svg'
import brave from '@/assets/extension-marks/brave-color.svg'
import n8n from '@/assets/extension-marks/n8n-color.svg'
import figma from '@/assets/extension-marks/figma-color.svg'
import linear from '@/assets/extension-marks/linear.svg'
import postgres from '@/assets/extension-marks/postgresql.svg'
import {
  CodeSquareSlashIcon,
  FlashIcon,
  GridIcon,
  GlobeIcon,
  McpIcon,
  PluginIcon,
  ToolsSkillsIcon
} from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import type { ExtensionIdentity } from './extension-library'

const mono: Record<string, string> = {
  'OpenAI Docs': openai,
  GitHub: github,
  Vercel: vercel,
  Docker: docker,
  Sentry: sentry,
  Railway: railway,
  Notion: notion,
  Linear: linear,
  PostgreSQL: postgres
}
const color: Record<string, string> = {
  Cloudflare: cloudflare,
  Obsidian: obsidian,
  Firecrawl: firecrawl,
  'Brave Search': brave,
  n8n,
  Figma: figma
}
export function ResourceIcon({ item, size = 'row' }: { item: ExtensionIdentity; size?: 'row' | 'tiny' | 'large' }) {
  const name = item.artwork === undefined ? item.name : (item.artwork ?? '')
  const Icon =
    item.name === 'Playwright'
      ? GlobeIcon
      : item.name === 'Release tools'
        ? FlashIcon
        : item.name === 'frontend-design'
          ? GridIcon
          : item.name.startsWith('code-review')
            ? CodeSquareSlashIcon
            : item.kind === 'MCP server'
              ? McpIcon
              : item.kind === 'Skill'
                ? ToolsSkillsIcon
                : PluginIcon
  const inner = size === 'tiny' ? 'size-4' : size === 'large' ? 'size-9' : 'size-6'
  return (
    <span
      aria-hidden="true"
      className={cn(
        'flex shrink-0 items-center justify-center',
        size === 'tiny'
          ? 'size-7 rounded-lg bg-panel'
          : size === 'large'
            ? 'surface-inset size-16'
            : 'surface-inset size-10'
      )}
    >
      {Object.hasOwn(color, name) ? (
        <img alt="" src={color[name]} className={inner} />
      ) : Object.hasOwn(mono, name) ? (
        <span
          className={cn('bg-current', inner)}
          style={{ mask: 'url("' + mono[name] + '") no-repeat center / contain' }}
        />
      ) : (
        <Icon className={cn('text-secondary-foreground', inner)} />
      )}
    </span>
  )
}

export function CollectionArtwork({ globe }: { globe: boolean }) {
  const id = useId()
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 204 144"
      fill="none"
      className="pointer-events-none absolute inset-y-0 right-0 h-full w-auto text-secondary-foreground @max-sm/panel:w-36 @max-2xs/panel:hidden"
    >
      <defs>
        <pattern id={id + 'dots'} width="5" height="5" patternUnits="userSpaceOnUse">
          <circle cx="1" cy="1" r=".65" fill="currentColor" />
        </pattern>
        <pattern id={id + 'hatch'} width="4" height="4" patternUnits="userSpaceOnUse" patternTransform="rotate(30)">
          <path d="M0 0V4" stroke="currentColor" strokeWidth="1.3" />
        </pattern>
        <radialGradient id={id + 'fade'}>
          <stop offset=".24" stopColor="white" />
          <stop offset="1" stopColor="white" stopOpacity="0" />
        </radialGradient>
        <mask id={id + 'mask'}>
          <ellipse cx="119" cy="72" rx="101" ry="94" fill={'url(#' + id + 'fade)'} />
        </mask>
      </defs>
      <path d="M0 0H204V144H0Z" mask={'url(#' + id + 'mask)'} fill={'url(#' + id + 'dots)'} opacity=".43" />
      <g stroke="currentColor" strokeLinecap="round" strokeLinejoin="round">
        {globe ? (
          <g transform="translate(115 74)">
            <g transform="rotate(-19)">
              <ellipse rx="82" ry="19" transform="rotate(-10)" opacity=".65" />
              <circle r="46" fill="var(--inset)" />
              <path
                d="M-1 -46 Q-54 -12 -9 45 A46 46 0 0 1 -1 -46"
                stroke="none"
                fill={'url(#' + id + 'dots)'}
                opacity=".9"
              />
              <g strokeWidth=".85" opacity=".8">
                <ellipse rx="35" ry="46" />
                <ellipse rx="16" ry="46" />
                <path d="M0 -46V46 M-46 0H46 M-43 -16 Q0 -11 43 -16 M-35 -30Q0 -22 35 -30 M-43 16Q0 23 43 16 M-34 31Q0 40 34 31 M-23 -39 Q0 -33 23 -39" />
              </g>
              <path
                d="M-12 -43 Q-23 -26 -22 -11 L-16 -7 L-9 -12 L-4 -11 L-5 -24 L2 -32 L-1 -42Z M-21 0L-17 -4L-5 1L-1 7L-6 13L-18 19L-21 28L-26 21L-28 7Z M9 -31L16 -33L24 -25L29 -24L38 -10L34 -7L27 -11L21 -4L14 -5L12 -12L5 -14L10 -21Z M7 1L14 -3L21 3L25 11L17 27L11 24L11 15L5 9Z"
                fill="currentColor"
                opacity=".22"
                stroke="none"
              />
              <g transform="rotate(-10)">
                <path d="M-82 0 A82 19 0 0 0 82 0" stroke="var(--inset)" strokeWidth="4" />
                <path d="M-82 0 A82 19 0 0 0 82 0" strokeWidth="1.5" />
                <circle cx="61" cy="12.6" r="3" fill="currentColor" />
              </g>
            </g>
            <path d="M-51 -43 v10 M-56 -38 h10 M46 32 v7 M42.5 35.5h7 M-62 2v4 M-64 4h4" />
          </g>
        ) : (
          <g transform="translate(112 73)">
            <path d="M-80 21L45 -44 M-46 53L79 -12M-75 -16L53 51M-48 -43L76 22" strokeDasharray="2 4" opacity=".46" />
            {[20, 0, -20].map((y, i) => (
              <g key={y} transform={'translate(0 ' + y + ')'}>
                <path d="M-53 0L0 -27L53 0V7L0 34L-53 7Z" fill="var(--inset)" />
                <path d="M-53 0L0 27V34L-53 7Z" fill={'url(#' + id + 'hatch)'} />
                <path d="M0 27L53 0V7L0 34Z" fill="currentColor" fillOpacity=".21" />
                <path d="M-53 0L0 27L53 0M0 27V34" />
                {i === 2 ? (
                  <g>
                    <path d="M-42 0L0 -21L42 0L0 21Z" fill={'url(#' + id + 'dots)'} opacity=".45" />
                    <path d="M-10 -5L-21 0L-10 5 M10 -5L21 0L10 5 M6 -9L-6 9" strokeWidth="2" />
                  </g>
                ) : (
                  <path d="M34 14L41 10" strokeWidth="1.5" />
                )}
              </g>
            ))}
            <path d="M-58 -38v8 M-62 -34h8 M53 -49v6 M50 -46h6 M48 38v8 M44 42h8" />
          </g>
        )}
      </g>
    </svg>
  )
}
