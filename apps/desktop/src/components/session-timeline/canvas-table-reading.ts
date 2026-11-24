// Pending GEN-250 design (not approved), after the owner's adoption of fullness proposal 3: a
// Markdown table sits on the canvas, out of its well. A rule under the header, a fainter rule
// between rows, the first column on the reply's edge. Drawn here as a wrapper over today's
// approved Markdown; adopted, these become the `table`, `th` and `td` of `chat-markdown.tsx`,
// whose scroll wrapper then also takes `tabIndex={0}`, `role="region"` and a name, so a table
// wider than the column can be scrolled from the keyboard in WebKit.
import { cn } from '@/lib/class-names'

export const canvasTableReading = cn(
  // The well goes: no tone, no radius. The wrapper still scrolls sideways when the table is wider.
  '[&_div:has(>table)]:my-4 [&_div:has(>table)]:rounded-none [&_div:has(>table)]:bg-transparent',
  // Header: the strong text step over the rule that already ends it.
  '[&_th]:py-2 [&_th]:whitespace-nowrap [&_th:first-child]:pl-0 [&_th:last-child]:pr-0',
  // Rows: the same rule, one per row, with room to read; numbers keep their columns. A value
  // never breaks inside its cell ("1,702 ms" stays whole): a wide table scrolls sideways instead.
  '[&_td]:border-b [&_td]:border-chat-code-border [&_td]:py-2 [&_td]:whitespace-nowrap [&_td]:tabular-nums',
  '[&_td:first-child]:pl-0 [&_td:last-child]:pr-0 [&_tr:last-child>td]:border-b-0'
)
