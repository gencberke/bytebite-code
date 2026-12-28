// Regenerate the app's monochrome SVG catalog after changing the desktop
// icons. This is a source conversion, not a runtime or Cargo dependency.
import { createRequire } from 'node:module'
import { readFile, writeFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'

const desktop = new URL('../apps/desktop/', import.meta.url)
const require = createRequire(new URL('package.json', desktop))
const { tsImport } = require('tsx/esm/api')
const { createElement } = require('react')
const { renderToStaticMarkup } = require('react-dom/server')
const source = await tsImport('./src/components/ui/icons.tsx', {
  parentURL: new URL('package.json', desktop).href,
  tsconfig: fileURLToPath(new URL('tsconfig.app.json', desktop))
})
const catalog = new Map()
for (const [name, Icon] of Object.entries(source)) {
  if (!name.endsWith('Icon')) continue
  const shape = renderToStaticMarkup(createElement(Icon))
  const slug = / data-icon="([a-z0-9-]+)"/.exec(shape)?.[1]
  assert.ok(slug && !catalog.has(slug), 'missing or duplicate icon ' + name)
  assert.match(shape, /^<svg [^>]*>(?:<(?:path|circle|rect|g|line|polyline|polygon)\b[^>]*>(?:<\/\w+>)?)+<\/svg>$/)
  assert.doesNotMatch(shape, /[#]|\bon\w+=|\bhref=|url\(/i)
  // GPUI tints the rendered mask using the current theme.
  const svg = shape.replace(/ (?:aria-hidden|class|data-icon)="[^"]*"/g, '').replaceAll('currentColor', 'black')
  catalog.set(slug, svg)
}
assert.ok(catalog.has('record') && catalog.has('stop'))
const output = new URL('../apps/native/assets/icons.rs', import.meta.url)
const lines = [
  '// Generated from apps/desktop/src/components/ui/icons.tsx by node scripts/native-icons.mjs.',
  '// For attribution and licensing see THIRD_PARTY_NOTICES.md.',
  'static ICONS: &[(&str, &[u8])] = &[',
  ...Array.from(catalog.keys())
    .sort((a, b) => (a + '.svg' < b + '.svg' ? -1 : 1))
    .map((key) => '    ("icons/' + key + '.svg", br#"' + catalog.get(key) + '"#),'),
  '];',
  ''
].join('\n')
if (process.argv.includes('--check')) {
  assert.ok((await readFile(output, 'utf8')) === lines, 'refresh the catalog with node scripts/native-icons.mjs')
} else {
  await writeFile(output, lines)
}
console.log('Native SVGs:', catalog.size)
