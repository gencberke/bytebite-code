import { parseFragment, type DefaultTreeAdapterMap } from 'parse5'
import { visualExpression, type VisualExpression } from './visual-expression'

type Child = DefaultTreeAdapterMap['childNode']
type Element = DefaultTreeAdapterMap['element']
type TextTag =
  | 'p'
  | 'div'
  | 'span'
  | 'strong'
  | 'b'
  | 'em'
  | 'small'
  | 'br'
  | 'code'
  | 'ul'
  | 'ol'
  | 'li'
  | 'section'
  | 'summary'
  | 'details'
  | 'h3'
  | 'h4'
export type Part =
  | string
  | { tag: TextTag; children: Part[]; open?: boolean }
  | { tag: 'range'; name: string; label: string; min: number; max: number; step: number }
  | { tag: 'output' | 'meter'; value: VisualExpression; min: number; max: number; label?: string }

const textTags = new Set<TextTag>([
  'p',
  'div',
  'span',
  'strong',
  'b',
  'em',
  'small',
  'br',
  'code',
  'ul',
  'ol',
  'li',
  'section',
  'summary',
  'details',
  'h3',
  'h4'
])
const textTag = (tag: string): tag is TextTag => textTags.has(tag as TextTag)

function attributes(node: Element, allowed: string[]) {
  const result = new Map<string, string>()
  for (const { name, value } of node.attrs) {
    if (!allowed.includes(name)) throw new Error('Unsupported HTML attribute.')
    result.set(name, value.trim())
  }
  return result
}

function number(value: string | undefined, fallback: number) {
  if (value === undefined) return fallback
  if (!value || !Number.isFinite(Number(value)) || Math.abs(Number(value)) > 1e12) throw new Error('Invalid number.')
  return Number(value)
}

/**
 * Parse only into data. Never mount, serialize or spread the supplied nodes/attributes.
 * The renderer consumes a closed vocabulary, with no host APIs, CSS, IDs or URLs.
 */
export function visualFragment(source: string) {
  if (!source.trim() || source.length > 16384 || source.split('<').length > 512)
    throw new Error('Expected a small HTML fragment.')
  const root = parseFragment(source, {
    onParseError() {
      throw new Error('Invalid HTML.')
    }
  })
  const names = new Set<string>()
  const initial = new Map<string, number>()
  const tabs = new Map<string, Part[]>()
  let count = 0
  function check(nodes: Child[], depth: number) {
    if (depth > 12) throw new Error('Visual is nested too deeply.')
    for (const node of nodes) {
      if (++count > 384) throw new Error('Visual has too many elements.')
      if (!('tagName' in node)) continue
      if (node.namespaceURI !== 'http://www.w3.org/1999/xhtml') throw new Error('Unsupported markup.')
      if (node.tagName === 'input') {
        const name = node.attrs.find((a) => a.name === 'name')?.value
        if (!name || !/^[a-zA-Z_]\w{0,31}$/.test(name) || names.has(name) || names.size >= 12)
          throw new Error('Expected distinct slider names.')
        names.add(name)
      }
      check(node.childNodes, depth + 1)
    }
  }
  check(root.childNodes, 0)

  function slider(input: Element, title?: string): Part {
    const attrs = attributes(input, ['type', 'name', 'min', 'max', 'step', 'value', 'aria-label'])
    if (attrs.get('type') !== 'range') throw new Error('Only range inputs are supported.')
    const name = attrs.get('name')!
    const min = number(attrs.get('min'), 0)
    const max = number(attrs.get('max'), 100)
    const step = number(attrs.get('step'), 1)
    const value = number(attrs.get('value'), min)
    if (min >= max || step < 0.000001 || (max - min) / step > 1e6 || value < min || value > max)
      throw new Error('Invalid slider range.')
    initial.set(name, value)
    return { tag: 'range', name, label: title || attrs.get('aria-label') || name, min, max, step }
  }

  function parts(nodes: Child[]): Part[] {
    const result: Part[] = []
    for (const node of nodes) {
      if ('value' in node) {
        if (node.value.trim() || node.value === ' ') result.push(node.value)
        continue
      }
      if (!('tagName' in node)) continue
      const tag = node.tagName
      if (tag === 'input') {
        result.push(slider(node))
      } else if (tag === 'label') {
        attributes(node, [])
        const fields = node.childNodes.filter((child) => 'tagName' in child)
        const field = fields[0]
        if (fields.length !== 1 || !field || !('tagName' in field) || field.tagName !== 'input')
          throw new Error('Wrap a single range input in each label.')
        const title = node.childNodes
          .map((child) => ('value' in child ? child.value : ''))
          .join('')
          .trim()
        result.push(slider(field, title))
      } else if (tag === 'output' || tag === 'meter') {
        if (node.childNodes.some((child) => 'tagName' in child)) throw new Error('Expected plain fallback text.')
        const attrs = attributes(node, ['value', 'data-expr', 'min', 'max', 'aria-label'])
        const min = number(attrs.get('min'), 0)
        const max = number(attrs.get('max'), 1)
        if (tag === 'meter' && min >= max) throw new Error('Invalid chart range.')
        const value = visualExpression(attrs.get('data-expr') ?? attrs.get('value') ?? '', names)
        result.push({ tag, value, min, max, label: attrs.get('aria-label') })
      } else if (textTag(tag)) {
        const attrs = attributes(node, tag === 'details' ? ['open'] : tag === 'section' ? ['data-tab'] : [])
        const tab = attrs.get('data-tab')
        if (tab !== undefined) {
          if (!tab || tab.length > 64 || tabs.has(tab) || node.parentNode !== root || tabs.size >= 8)
            throw new Error('Use distinct top-level tabs.')
          tabs.set(tab, parts(node.childNodes))
        } else {
          result.push({ tag, children: parts(node.childNodes), open: attrs.has('open') })
        }
      } else throw new Error('Unsupported HTML element.')
    }
    return result
  }
  const content = parts(root.childNodes)
  if (!content.length && !tabs.size) throw new Error('Empty visual.')
  return { content, tabs, initial }
}
