import type { LanguageFn } from 'highlight.js'
import type { ReactNode } from 'react'

// Keep this list explicit. A fence never becomes a module path, and unused grammars stay unloaded.
const grammars = new Map<string, () => Promise<{ default: LanguageFn }>>([
  ['typescript', () => import('highlight.js/lib/languages/typescript')],
  ['javascript', () => import('highlight.js/lib/languages/javascript')],
  ['python', () => import('highlight.js/lib/languages/python')],
  ['rust', () => import('highlight.js/lib/languages/rust')],
  ['bash', () => import('highlight.js/lib/languages/bash')],
  ['powershell', () => import('highlight.js/lib/languages/powershell')],
  ['json', () => import('highlight.js/lib/languages/json')],
  ['xml', () => import('highlight.js/lib/languages/xml')],
  ['css', () => import('highlight.js/lib/languages/css')],
  ['go', () => import('highlight.js/lib/languages/go')],
  ['sql', () => import('highlight.js/lib/languages/sql')],
  ['yaml', () => import('highlight.js/lib/languages/yaml')],
  ['ini', () => import('highlight.js/lib/languages/ini')],
  ['diff', () => import('highlight.js/lib/languages/diff')],
  ['c', () => import('highlight.js/lib/languages/c')],
  ['cpp', () => import('highlight.js/lib/languages/cpp')],
  ['csharp', () => import('highlight.js/lib/languages/csharp')],
  ['java', () => import('highlight.js/lib/languages/java')],
  ['kotlin', () => import('highlight.js/lib/languages/kotlin')],
  ['swift', () => import('highlight.js/lib/languages/swift')],
  ['ruby', () => import('highlight.js/lib/languages/ruby')],
  ['php', () => import('highlight.js/lib/languages/php')],
  ['dockerfile', () => import('highlight.js/lib/languages/dockerfile')],
  ['markdown', () => import('highlight.js/lib/languages/markdown')]
])
const aliases = new Map([
  ['ts', 'typescript'],
  ['tsx', 'typescript'],
  ['js', 'javascript'],
  ['jsx', 'javascript'],
  ['py', 'python'],
  ['rs', 'rust'],
  ['sh', 'bash'],
  ['shell', 'bash'],
  ['zsh', 'bash'],
  ['ps1', 'powershell'],
  ['html', 'xml'],
  ['svg', 'xml'],
  ['yml', 'yaml'],
  ['toml', 'ini'],
  ['c++', 'cpp'],
  ['c#', 'csharp'],
  ['cs', 'csharp'],
  ['kt', 'kotlin'],
  ['rb', 'ruby'],
  ['md', 'markdown'],
  ['docker', 'dockerfile']
])

function colorOf(span: Element) {
  const names = span.classList
  if (names.contains('hljs-comment')) return 'var(--chat-foreground-faint)'
  if (names.contains('hljs-keyword') || names.contains('hljs-name') || names.contains('hljs-meta'))
    return 'var(--syntax-keyword)'
  if (names.contains('hljs-type') || names.contains('class_') || names.contains('hljs-built_in'))
    return 'var(--syntax-type)'
  if (names.contains('hljs-title') || names.contains('hljs-selector-class')) return 'var(--syntax-function)'
  if (names.contains('hljs-string') || names.contains('hljs-regexp') || names.contains('hljs-addition'))
    return 'var(--syntax-string)'
  if (names.contains('hljs-number') || names.contains('hljs-literal')) return 'var(--syntax-number)'
  if (names.contains('hljs-attr') || names.contains('hljs-attribute') || names.contains('hljs-deletion'))
    return 'var(--syntax-constant)'
}

/** Only text and known colors reach React. Never mount highlighter HTML or auto-detect a language. */
export async function highlightCode(code: string, language: string, signal: AbortSignal) {
  const lang = aliases.get(language) ?? language
  const grammar = grammars.get(lang)
  if (!grammar || code.split('\n').some((line) => line.length > 2000)) return
  const [{ default: highlighter }, { default: definition }, { default: purify }] = await Promise.all([
    import('highlight.js/lib/core'),
    grammar(),
    import('dompurify')
  ])
  if (signal.aborted) return
  if (!highlighter.getLanguage(lang)) highlighter.registerLanguage(lang, definition)
  const { value } = highlighter.highlight(code, { language: lang, ignoreIllegals: true })
  const fragment = purify.sanitize(value.replaceAll('\r', '&#13;'), {
    ALLOWED_TAGS: ['span'],
    ALLOWED_ATTR: ['class'],
    RETURN_DOM_FRAGMENT: true
  })
  if (fragment.textContent !== code || fragment.querySelectorAll('span').length > 3000) return
  const nodes = document.createTreeWalker(fragment, NodeFilter.SHOW_TEXT)
  const runs: ReactNode[] = []
  for (let node = nodes.nextNode(); node; node = nodes.nextNode()) {
    const color = node.parentElement && colorOf(node.parentElement)
    runs.push(
      color ? (
        <span key={runs.length} style={{ color }}>
          {node.textContent}
        </span>
      ) : (
        node.textContent
      )
    )
  }
  return runs
}
