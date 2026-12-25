import { useEffect, useState, type ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { CodeSquareSlashIcon, EyeIcon } from '@/components/ui/icons'
import { BlockHeader } from './block-header'
import { CopyButton } from './copy-button'
import { enqueuePreview, useNearViewport } from './use-near-viewport'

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
  const lang = language && language.length <= 48 ? language.toLowerCase() : ''
  const diagram = lang === 'mermaid'
  const formula = lang === 'math' || lang === 'latex'
  const visual = lang === 'visual'
  const rich = diagram || formula || visual
  const [failed, setFailed] = useState<{ code: string; language: string }>()
  const limit = visual ? 16384 : diagram ? 12000 : formula ? 4096 : 32000
  const eligible = !!lang && lang !== 'text' && lang !== 'plaintext' && code.length <= limit && !!code.trim()
  const [ref, near] = useNearViewport<HTMLDivElement>(enhance && eligible)
  const [result, setResult] = useState<Preview>()
  const preview = eligible && result?.language === lang && result.code === code ? result : undefined
  const [showingSource, setShowingSource] = useState(false)
  const unavailable = !eligible || (failed?.code === code && failed.language === lang)
  const sourceVisible = !enhance || showingSource

  useEffect(() => {
    if (!eligible || !near || preview) return
    const controller = new AbortController()
    const { signal } = controller
    enqueuePreview(signal, async () => {
      try {
        const body = await prepare(code, lang, signal)
        if (signal.aborted) return
        if (!body) {
          if (rich) setFailed({ code, language: lang })
          return
        }
        setFailed(undefined)
        setShowingSource(false)
        setResult({ code, language: lang, body })
      } catch {
        if (rich && !signal.aborted) setFailed({ code, language: lang })
      }
    })
    return () => controller.abort()
  }, [code, lang, eligible, near, preview, rich])

  return (
    <div ref={ref} data-slot="chat-code-block" className="surface-inset group/code relative my-3 overflow-hidden">
      {language ? (
        <BlockHeader
          actions={
            <>
              {enhance && preview && rich && (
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
          {enhance && visual ? 'Visual' : language}
          {enhance && rich && unavailable && <span className="ml-2 font-normal">Preview unavailable</span>}
        </BlockHeader>
      ) : (
        <CopyButton
          text={code}
          label="Copy code"
          className="absolute top-1 right-1 can-hover:opacity-0 can-hover:group-focus-within/code:opacity-100 can-hover:group-hover/code:opacity-100"
        />
      )}
      {preview && rich && (
        <div hidden={sourceVisible} aria-hidden={sourceVisible}>
          {preview.body}
        </div>
      )}
      {(!preview || !rich || sourceVisible) && (
        <pre className="overflow-x-auto px-3 py-2 font-mono text-chat-code text-chat-code-foreground">
          <code>{preview && !sourceVisible ? preview.body : code}</code>
        </pre>
      )}
    </div>
  )
}
