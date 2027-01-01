// Fixed data for the reader drafts. Delete with them.
import { readerLines } from './reader-code-draft'
import type { ReaderFileView } from './file-reader-draft'

/** The start of this app's own appearance-root.ts, with an invented uncommitted change. */
const appearance = ` import type { AppearanceSource } from '@/app-source/appearance-source'
 import type { AppearancePreferences } from '@/generated/contracts'
 import { applyColors, colorTheme } from '../lib/color-theme.ts'

 const systemDark = () => window.matchMedia('(prefers-color-scheme: dark)')

 /**
  * Puts the appearance on the root element, where the tokens in main.css read it: the mode's colors, the
  * theme's or the user's own (\`applyColors\`), and \`data-motion\` for Full or Reduced motion.
  */
 export function applyAppearance(root: HTMLElement, value: AppearancePreferences, prefersDark: boolean) {
   const mode = value.mode === 'system' ? (prefersDark ? 'dark' : 'light') : value.mode
   applyColors(root, value[\`\${mode}Colors\`] ?? colorTheme(value.colorTheme)[mode], value.contrast, mode)
-  if (value.providerColors) delete root.dataset.providerColors
-  else root.dataset.providerColors = 'off'
+  setOrClear(root, 'providerColors', value.providerColors ? undefined : 'off')
   // Translucent surfaces need an unpainted page behind them. Every surface reads it from the root.
   if (value.translucency === 'off') delete root.dataset.windowMaterial
   else root.dataset.windowMaterial = value.translucency
   root.style.setProperty('--ui-font-size', \`\${value.uiFontSize}px\`)
   root.style.setProperty('--code-font-size', \`\${value.codeFontSize}px\`)
 }

+/** Absent means the default, so a stylesheet never has to name it. */
+function setOrClear(root: HTMLElement, name: string, value?: string) {
+  if (value === undefined) delete root.dataset[name]
+  else root.dataset[name] = value
+}
+
 /** Keeps the root element in step with the source and with the system's light or dark. */
 export function followAppearance(source: AppearanceSource, root = document.documentElement) {
   const query = systemDark()
   const apply = () => applyAppearance(root, source.read().draft, query.matches)
   apply()
 }`

export const codeFile: ReaderFileView = {
  kind: 'code',
  path: 'apps/desktop/src/app/appearance-root.ts',
  counts: { additions: 7, deletions: 2 },
  lines: readerLines(appearance)
}

export const markdownFile: ReaderFileView = {
  kind: 'markdown',
  path: 'docs/specs/background-tasks.md',
  text: `# Background tasks

Work a provider keeps running after the tool call that started it, such as a dev server. It belongs to its **Session** and outlives the Turn.

## States

| State | Meaning | Stop |
| --- | --- | --- |
| Running | The provider reports output or a live process | Offered |
| Stopping | Stop was sent and not confirmed | Waits |
| Ended | The provider reported an exit | Hidden |

## Output

The tail keeps the most recent 256 KiB. Older output is dropped and the count is shown.

\`\`\`rust
pub struct OutputTail {
    bytes: VecDeque<u8>,
    dropped: u64,
}
\`\`\`

## Before release

- [x] Stop reaches the provider's own task
- [x] A restart keeps the last state
- [ ] Measure a noisy task for an hour
`
}

// A printed page keeps its own paper and ink in both themes.
const ink = { '--paper': 'white', '--ink': '#222', '--ink-soft': '#777', '--rule': '#ddd' } as Record<string, string> // ui-check-ignore raw-color: a sample printed page

const Lines = ({ widths }: { widths: number[] }) => (
  <div className="flex flex-col gap-1.5">
    {widths.map((width, index) => (
      <span key={index} className="h-1 rounded-full bg-(--rule)" style={{ width: `${width}%` }} />
    ))}
  </div>
)

const firstPage = (
  <div style={{ ...ink, aspectRatio: '1 / 1.3' }} className="flex flex-col gap-4 bg-(--paper) p-8 text-(--ink)">
    <p className="text-xs text-(--ink-soft)">Quarterly report · Q4 2026</p>
    <h2 className="text-title">Settlement latency</h2>
    <p className="text-row">Median settlement fell from 840 ms to 310 ms after the queue moved to batched writes.</p>
    <div className="flex h-32 items-end gap-3 border-b border-(--rule) px-2">
      {[92, 88, 71, 64, 42, 36, 33].map((height, index) => (
        <span key={index} className="flex-1 bg-(--ink-soft)" style={{ height: `${height}%` }} />
      ))}
    </div>
    <Lines widths={[100, 96, 99, 91, 97, 62]} />
    <Lines widths={[98, 100, 94, 40]} />
  </div>
)
const secondPage = (
  <div style={{ ...ink, aspectRatio: '1 / 1.3' }} className="flex flex-col gap-4 bg-(--paper) p-8 text-(--ink)">
    <h3 className="text-row font-medium">Method</h3>
    <Lines widths={[100, 97, 92, 99, 55]} />
  </div>
)

export const pdfFile: ReaderFileView = {
  kind: 'pages',
  path: 'reports/settlement-q4.pdf',
  total: 12,
  pages: [firstPage, secondPage]
}

export const tableFile: ReaderFileView = {
  kind: 'table',
  path: 'data/settlements.csv',
  total: 1248,
  header: ['Batch', 'Region', 'Entries', 'Median ms', 'Failed'],
  rows: [
    ['2026-12-01-a', 'eu-west', '12,480', '318', '0'],
    ['2026-12-01-b', 'eu-west', '11,902', '304', '2'],
    ['2026-12-02-a', 'us-east', '18,211', '342', '0'],
    ['2026-12-02-b', 'us-east', '17,640', '329', '1'],
    ['2026-12-03-a', 'eu-west', '12,007', '297', '0'],
    ['2026-12-03-b', 'ap-south', '6,455', '411', '7'],
    ['2026-12-04-a', 'eu-west', '12,733', '301', '0'],
    ['2026-12-04-b', 'us-east', '18,902', '336', '0'],
    ['2026-12-05-a', 'ap-south', '6,120', '398', '3']
  ]
}
