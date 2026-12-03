// The words of reasoning efforts. Providers name an effort by its id; an abbreviated id is spelled out.
const spelledOut: Record<string, string> = { xhigh: 'Extra high' }

/** "Extra high" for `xhigh`; any other id capitalized, so "medium" reads "Medium". */
export function effortLabel(id: string): string {
  return spelledOut[id] ?? id.charAt(0).toUpperCase() + id.slice(1)
}
