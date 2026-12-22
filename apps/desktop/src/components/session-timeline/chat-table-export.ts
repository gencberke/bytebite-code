import type { Element, ElementContent } from 'hast'

export type TableFormat = 'Markdown' | 'CSV'

function elements(node: Element) {
  return node.children.filter((child): child is Element => child.type === 'element')
}

// Keep the parsed destinations. A local file may already be a button on the canvas.
export function tableRows(table: Element) {
  return elements(table).flatMap((section) => elements(section).map(elements))
}

function escapeText(text: string) {
  return text.replace(/[\\|`*_~[\]<>]/g, '\\$&').replace(/&(?=#?\w+;)/g, '&amp;')
}

function inline(node: ElementContent, markdown: boolean): string {
  if (node.type === 'text') return markdown ? escapeText(node.value) : node.value
  if (node.type !== 'element') return ''
  const image = node.tagName === 'img'
  const text = image
    ? String(node.properties.alt ?? '')
    : node.children.map((child) => inline(child, markdown && node.tagName !== 'code')).join('')
  if (!markdown) return text
  if (node.tagName === 'strong') return `**${text}**`
  if (node.tagName === 'em') return `*${text}*`
  if (node.tagName === 'del') return `~~${text}~~`
  if (node.tagName === 'code') {
    let longest = 0
    for (const run of text.matchAll(/`+/g)) longest = Math.max(longest, run[0].length)
    const fence = '`'.repeat(longest + 1)
    const pad = /^`|`$|^ .* $/.test(text) && text.trim() ? ' ' : ''
    return fence + pad + text.replaceAll('|', '\\|') + pad + fence
  }
  if (image || node.tagName === 'a') {
    const target = image ? node.properties.src : node.properties.href
    const label = image ? escapeText(text) : text
    if (typeof target !== 'string' || !target) return label
    const url = target.replace(/[|<>\s]/g, encodeURIComponent).replace(/[()\\]/g, '\\$&')
    return `${image ? '!' : ''}[${label}](${url})`
  }
  return text
}

export function cellValue(cell: Element) {
  return inline(cell, false)
}

const decimal = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i

function csvField(cell: Element) {
  const value = cellValue(cell)
  // CSV quoting protects boundaries, but spreadsheets still evaluate quoted formulas.
  const prefix = /^[\s\p{Cf}]*[=+@\-＝＋＠－]/u.test(value) && !decimal.test(value.trim()) ? "'" : ''
  return `"${prefix}${value.replaceAll('"', '""')}"`
}

function alignment(cell: Element) {
  switch (cell.properties.align) {
    case 'left':
      return ':---'
    case 'right':
      return '---:'
    case 'center':
      return ':---:'
    default:
      return '---'
  }
}

export function exportTable(rows: Element[][], format: TableFormat) {
  if (format === 'CSV') return rows.map((row) => row.map(csvField).join(',')).join('\r\n')
  const lines = rows.map((row) => row.map((cell) => inline(cell, true)))
  lines.splice(1, 0, (rows[0] ?? []).map(alignment))
  return lines.map((line) => `| ${line.join(' | ')} |`).join('\n')
}

export function compareValues(a: string, b: string) {
  const numericA = decimal.test(a)
  const numericB = decimal.test(b)
  if (numericA && numericB) return Number(a) - Number(b)
  if (numericA !== numericB) return numericA ? -1 : 1
  return a.localeCompare(b, undefined, { numeric: true })
}
