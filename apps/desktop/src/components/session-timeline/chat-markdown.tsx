import { createContext, useContext, type ComponentProps, type ReactNode } from 'react'
import Markdown, { defaultUrlTransform, type Components, type UrlTransform } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { cn } from '@/lib/class-names'
import { ChatCodeBlock } from './chat-code-block'
import {
  fileReferenceLabel,
  OpenFileContext,
  parseFileHref,
  parsePathWithLine,
  type FileReference
} from './file-reference'
import { rehypeWordSpans } from './rehype-word-spans'

// Headings stay inside the chat type scale (STYLEGUIDE, Chat surface): weight and
// spacing set them apart, not size.
// ui-check-ignore font-weight: an author's Markdown emphasis
const heading = 'mt-4 mb-2 text-sm font-semibold text-chat-foreground-strong first:mt-0'

const components: Components = {
  p: ({ node: _node, ...props }) => <p className="my-2 first:mt-0 last:mb-0" {...props} />,
  ul: ({ node: _node, ...props }) => <ul className="my-2 ml-6 list-disc space-y-1 [li_&]:my-1" {...props} />,
  ol: ({ node: _node, ...props }) => <ol className="my-2 ml-6 list-decimal space-y-1 [li_&]:my-1" {...props} />,
  h1: ({ node: _node, ...props }) => <h3 className={heading} {...props} />,
  h2: ({ node: _node, ...props }) => <h3 className={heading} {...props} />,
  h3: ({ node: _node, ...props }) => <h4 className={heading} {...props} />,
  strong: ({ node: _node, ...props }) => (
    // ui-check-ignore font-weight: an author's Markdown emphasis
    <strong className="font-semibold text-chat-foreground-strong" {...props} />
  ),
  a: ({ node: _node, href, children, ...props }) => {
    const reference = parseFileHref(href)
    if (reference) return <FileLink reference={reference}>{children}</FileLink>
    if (!href) return <span>{children}</span>
    return (
      <a
        className={cn(linkClass, 'rounded-xs transition-control focus-ring')}
        href={href}
        target="_blank"
        rel="noreferrer"
        {...props}
      >
        {children}
      </a>
    )
  },
  blockquote: ({ node: _node, ...props }) => (
    <blockquote className="my-2 border-l-2 pl-3 text-chat-foreground-faint" {...props} />
  ),
  table: ({ node: _node, ...props }) => (
    // A well, not a box: tone sets the table off; only the header keeps a rule over its rows.
    <div className="surface-inset my-3 overflow-x-auto">
      <table className="w-full border-collapse text-sm" {...props} />
    </div>
  ),
  th: ({ node: _node, ...props }) => (
    // ui-check-ignore font-weight: an author's Markdown emphasis
    <th className="border-b border-chat-code-border px-3 py-1.5 text-left font-semibold text-chat-foreground-strong" {...props} />
  ),
  td: ({ node: _node, ...props }) => <td className="px-3 py-1.5" {...props} />,
  pre: ({ children }) => <>{children}</>,
  code: ({ node: _node, className, children, ...props }: ComponentProps<'code'> & { node?: unknown }) => {
    const language = /language-(\S+)/.exec(className ?? '')?.[1]
    const text = String(children ?? '')
    // Fenced blocks end with a newline or carry a language; inline code does neither.
    if (language || text.endsWith('\n')) {
      return <ChatCodeBlock code={text.replace(/\n$/, '')} language={language} />
    }
    // Inside a file link already, so no button nests in another.
    const reference = useContext(InsideFileLink) ? undefined : parsePathWithLine(text)
    const code = (
      <code
        className="rounded-xs bg-chat-inline-code-surface px-1 py-px font-mono text-chat-code text-chat-code-foreground"
        {...props}
      >
        {children}
      </code>
    )
    return reference ? <FileLink reference={reference}>{code}</FileLink> : code
  }
}

// File destinations become buttons with structured local requests. Everything rendered
// as an actual URL still passes through react-markdown's default protocol filter.
const chatUrlTransform: UrlTransform = (url, key, node) => {
  if (key !== 'href' || node.tagName !== 'a') return defaultUrlTransform(url)
  if (parseFileHref(url)) return url
  return /^\s*(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(url) ? defaultUrlTransform(url) : ''
}

const InsideFileLink = createContext(false)

const linkClass = 'break-words text-chat-link underline decoration-chat-link/40 underline-offset-4 hover:decoration-chat-link'

/** A file reference in a reply (X21): opens the file at its line in the user's editor (CL11). */
function FileLink({ reference, children }: { reference: FileReference; children: ReactNode }) {
  const openFile = useContext(OpenFileContext)
  const title = `Open ${fileReferenceLabel(reference)} in your editor`
  return (
    // ui-check-ignore raw-button: a link inside a sentence; it wraps with the text, which no control shape does
    <button
      type="button"
      title={title}
      aria-label={openFile ? title : undefined}
      disabled={!openFile}
      onClick={() => openFile?.(reference)}
      className={cn(
        linkClass,
        'cursor-pointer rounded-xs text-left transition-control focus-ring disabled:cursor-default'
      )}
    >
      <InsideFileLink.Provider value>{children}</InsideFileLink.Provider>
    </button>
  )
}

// New words fade in over 300ms; words already on screen do not replay.
const wordFade =
  'motion-safe:[&_[data-word]]:transition-opacity motion-safe:[&_[data-word]]:duration-300 motion-safe:[&_[data-word]]:ease-out motion-safe:[&_[data-word]]:starting:opacity-0'

type ChatMarkdownProps = {
  text: string
  className?: string
  /** Fade in words as they arrive. For replies that are still streaming. */
  fadeWords?: boolean
}

/** Renders message markdown (GitHub flavored) with the chat tokens. */
export function ChatMarkdown({ text, className, fadeWords }: ChatMarkdownProps) {
  return (
    <div data-slot="chat-markdown" className={cn('min-w-0 break-words', fadeWords && wordFade, className)}>
      <Markdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={fadeWords ? [rehypeWordSpans] : []}
        components={components}
        urlTransform={chatUrlTransform}
      >
        {text}
      </Markdown>
    </div>
  )
}
