import { useEffect, useState, type ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { CodeSquareSlashIcon, EyeIcon } from '@/components/ui/icons'
import { BlockHeader } from './block-header'
import { CopyButton } from './copy-button'
import { useNearViewport } from './use-near-viewport'

type CodeBlockProps = { code: string; language?: string; enhance?: boolean }
type Preview = { code: string; language: string; body: ReactNode }

async function prepare(code: string, language: string, signal: AbortSignal) {
  if (language === 'visual') {
    const { renderVisual } = await import('./chat-visual')
    if (!signal.aborted) return renderVisual(code)
  } else if (language === 'mermaid') {
    const { renderDiagram } = await import('./chat-diagram')
    if (!signal.aborted) return renderDiagram(code, signal)
  } else if (language === 'math' || language === 'latex') {
    const { renderFormula } = await import('./chat-formula')
    if (!signal.aborted) return renderFormula(code)
  } else {
    const { highlightCode } = await import('./chat-syntax')
    if (!signal.aborted) return highlightCode(code, language, signal)
  }
}

/** A live fence stays plain. Enrich settled blocks independently, keeping Copy tied to the source. */
export function ChatCodeBlock({ code, language, enhance = false }: CodeBlockProps) {
  const lang = enhance && language && language.length <= 48 ? language.toLowerCase() : ''
  const diagram = lang === 'mermaid'
  const formula = lang === 'math' || lang === 'latex'
  const visual = lang === 'visual'
  const rich = diagram || formula || visual
  const [failed, setFailed] = useState<string>()
  const limit = visual ? 16384 : diagram ? 12000 : formula ? 4096 : 32000
  const eligible = !!lang && lang !== 'text' && lang !== 'plaintext' && code.length <= limit && !!code.trim()
  const [ref, near] = useNearViewport<HTMLDivElement>(eligible)
  const [result, setResult] = useState<Preview>()
  const preview = eligible && result?.language === lang && result.code === code ? result : undefined
  const [showingSource, setShowingSource] = useState(false)

  useEffect(() => {
    if (!eligible || !near || preview) return
    const controller = new AbortController()
    void prepare(code, lang, controller.signal).then(
      (body) => {
        if (!controller.signal.aborted && body) {
          setFailed(undefined)
          setShowingSource(false)
          setResult({ code, language: lang, body })
        }
      },
      () => {
        if (rich && !controller.signal.aborted) setFailed(code)
      }
    )
    return () => controller.abort()
  }, [code, lang, eligible, near, preview, rich])

  return (
    <div ref={ref} data-slot="chat-code-block" className="surface-inset group/code relative my-3 overflow-hidden">
      {language ? (
        <BlockHeader
          actions={
            <>
              {preview && rich && (
                <IconButton
                  size="xs"
                  label={
                    showingSource ? (diagram ? 'Show diagram' : visual ? 'Show visual' : 'Show formula') : 'Show code'
                  }
                  onClick={() => setShowingSource(!showingSource)}
                >
                  {showingSource ? <EyeIcon /> : <CodeSquareSlashIcon />}
                </IconButton>
              )}
              <CopyButton text={code} label="Copy code" />
            </>
          }
        >
          {visual ? 'Visual' : language}
          {rich && (failed === code || !eligible) && <span className="ml-2 font-normal">Preview unavailable</span>}
        </BlockHeader>
      ) : (
        <CopyButton
          text={code}
          label="Copy code"
          className="absolute top-1 right-1 opacity-0 group-focus-within/code:opacity-100 group-hover/code:opacity-100"
        />
      )}
      {preview && rich && <div hidden={showingSource}>{preview.body}</div>}
      {(!preview || !rich || showingSource) && (
        <pre className="overflow-x-auto px-3 py-2 font-mono text-chat-code text-chat-code-foreground">
          <code>{preview && !showingSource ? preview.body : code}</code>
        </pre>
      )}
    </div>
  )
}
