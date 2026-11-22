import {
  createContext,
  Fragment,
  memo,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ComponentProps,
  type ReactElement,
  type ReactNode
} from 'react'
import Markdown, { defaultUrlTransform, type Components, type UrlTransform } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { cn } from '@/lib/class-names'
import { prepareCoveredMarkdown, type CoveredMarkdown } from './covered-markdown'
import { ChatCodeBlock } from './chat-code-block'
import {
  fileReferenceLabel,
  OpenFileContext,
  parseFileHref,
  parsePathWithLine,
  type FileReference
} from './file-reference'
import {
  advanceMarkdownBlocks,
  markdownBlockGroups,
  MARKDOWN_BLOCK_GROUP,
  splitMarkdownTail,
  restoreParsedMarkdownBlock,
  type MarkdownBlocks,
  type PreparedMarkdownBlock
} from './markdown-blocks'
import { rehypeWordSpans, type ArrivedRuns } from './rehype-word-spans'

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
    <th
      // ui-check-ignore font-weight: an author's Markdown emphasis
      className="border-b border-chat-code-border px-3 py-1.5 text-left font-semibold text-chat-foreground-strong"
      {...props}
    />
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

const linkClass =
  'break-words text-chat-link underline decoration-chat-link/40 underline-offset-4 hover:decoration-chat-link'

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

// Newly arrived text fades in over 300ms; text already on screen does not replay.
const wordFade =
  'motion-safe:[&_[data-word]]:transition-opacity motion-safe:[&_[data-word]]:duration-300 motion-safe:[&_[data-word]]:ease-out motion-safe:[&_[data-word]]:starting:opacity-0'
/** How long a block keeps its fade spans after its text last changed: the 300 ms fade above, and a margin. */
export const WORD_SPANS_KEPT_MS = 400

type ChatMarkdownProps = {
  text: string
  className?: string
  /** Fade in words as they arrive. For replies that are still streaming. */
  fadeWords?: boolean
  /** Keep incremental block-by-block rendering while a reply streams, even when word fades are off. */
  streaming?: boolean
  /** Latest source received while Settings holds the displayed text still. */
  coveredSource?: string
}

const remarkPlugins = [remarkGfm]
const renderDocument = (text: string) =>
  Markdown({ children: text, remarkPlugins, components, urlTransform: chatUrlTransform })
/** A whole document arrives at once: all of its text is one run. */
const wholeRun: ArrivedRuns = { starts: [0] }

/** Parses only when its text or its fading runs change. */
const MarkdownSource = memo(function MarkdownSource({
  text,
  runs,
  prepared
}: {
  text: string
  runs?: ArrivedRuns
  prepared?: PreparedMarkdownBlock
}) {
  return (
    <Markdown
      remarkPlugins={prepared ? [[restoreParsedMarkdownBlock, prepared]] : remarkPlugins}
      rehypePlugins={runs ? [[rehypeWordSpans, runs, prepared?.offset ?? 0]] : []}
      components={components}
      urlTransform={chatUrlTransform}
    >
      {prepared ? '' : text}
    </Markdown>
  )
})

/** Render the prepared terminal tail, keeping the same owner if its source changes. */
const TerminalMarkdown = memo(function TerminalMarkdown({ text, markup }: { text: string; markup?: ReactElement }) {
  return markup ?? renderDocument(text)
})

/**
 * The whole text rendered as one document. Settled messages render this way, and so does
 * streamed text whose meaning crosses blocks (reference-style links, footnotes).
 */
export function ChatMarkdownDocument({ text, className, fadeWords }: ChatMarkdownProps) {
  return (
    <div data-slot="chat-markdown" className={cn('min-w-0 break-words', fadeWords && wordFade, className)}>
      <MarkdownSource text={text} runs={fadeWords ? wholeRun : undefined} />
    </div>
  )
}

/**
 * The runs of a streamed block's text that are still fading in: one run per update that
 * extended it. Once its text has not changed for the length of the fade, the block renders as
 * plain Markdown and later text starts a new run, so fade spans cover only recent text and
 * stay few however fast or long the reply is.
 */
function useArrivedRuns(text: string, fadeWords: boolean | undefined): ArrivedRuns | undefined {
  const [faded, setFaded] = useState<string>()
  // Derived from the previous state and this text only, so a render React discards changes nothing.
  const state = useRef<{ text: string; runs: ArrivedRuns }>({ text: '', runs: { starts: [] } })
  const previous = state.current
  if (text !== previous.text)
    state.current = {
      text,
      runs: {
        starts: fadeWords
          ? text.startsWith(previous.text)
            ? [...previous.runs.starts, previous.text.length]
            : [0]
          : []
      }
    }
  else if (faded === text && previous.runs.starts.length) state.current = { text, runs: { starts: [] } }
  const { runs } = state.current
  useEffect(() => {
    if (!runs.starts.length) return
    const timer = setTimeout(() => setFaded(text), WORD_SPANS_KEPT_MS)
    return () => clearTimeout(timer)
  }, [text, runs])
  // Settlement removes the opacity styling immediately. Let work already scheduled
  // for unchanged blocks remove their spans so the terminal render doesn't reparse them all.
  return runs.starts.length ? runs : undefined
}

/**
 * One top-level block, rendered again only when its own text changes or its words finish
 * fading. The newline before it is the one a whole-document render puts between top-level
 * blocks, so both give the same DOM.
 *
 * Caching the parsed MDAST node for the block's current text lets the fade-cleanup render
 * drop `<span data-word>` without re-parsing Markdown from scratch.
 */
const MarkdownBlock = memo(
  function MarkdownBlock({
    text,
    fadeWords,
    separated,
    prepared
  }: {
    text: string
    fadeWords?: boolean
    separated: boolean
    prepared?: PreparedMarkdownBlock
  }) {
    const cached = useRef<{ text: string; prepared: PreparedMarkdownBlock } | undefined>(undefined)
    if (prepared) cached.current = { text, prepared }
    else if (cached.current?.text !== text) cached.current = undefined
    const runs = useArrivedRuns(text, fadeWords)
    const activePrepared = prepared ?? (cached.current?.text === text ? cached.current.prepared : undefined)
    return (
      <>
        {separated && '\n'}
        <MarkdownSource text={text} runs={runs} prepared={activePrepared} />
      </>
    )
  },
  (previous, next) => previous.text === next.text && previous.separated === next.separated
)

/** The outer Markdown removes fade styling. A group only needs the flag when its text changes. */
const MarkdownBlockGroup = memo(
  function MarkdownBlockGroup({
    blocks,
    first,
    ready,
    fadeWords,
    prepared
  }: {
    blocks: string[]
    first: number
    ready?: CoveredMarkdown['sections']
    fadeWords?: boolean
    prepared?: ReadonlyMap<number, PreparedMarkdownBlock>
  }) {
    const children = []
    for (let offset = 0; offset < blocks.length; ) {
      const index = first + offset
      const section = ready?.get(index)
      if (section && section.blocks.every((source, i) => blocks[offset + i] === source)) {
        children.push(
          <Fragment key={index}>
            {index > 0 && '\n'}
            {section.markup}
          </Fragment>
        )
        offset += section.blocks.length
      } else {
        children.push(
          <MarkdownBlock
            key={index}
            text={blocks[offset]!}
            fadeWords={fadeWords}
            separated={index > 0}
            prepared={prepared?.get(index)}
          />
        )
        offset++
      }
    }
    return children
  },
  (previous, next) =>
    previous.blocks === next.blocks && previous.first === next.first && previous.prepared === next.prepared
)

function groupHasPrepared(
  prepared: ReadonlyMap<number, PreparedMarkdownBlock> | undefined,
  first: number,
  length: number
) {
  if (!prepared) return false
  const end = first + length
  for (const index of prepared.keys()) if (index >= first && index < end) return true
  return false
}

/**
 * Streamed text, block by block: each update parses only the blocks that can still change
 * and renders only blocks whose text changed, so its cost does not grow with the message.
 */
function StreamedMarkdown({ text, fadeWords, streaming, coveredSource }: ChatMarkdownProps) {
  // Each state is derived from the one before it and its own source only, so a render React
  // discards leaves nothing wrong behind: text that does not extend it starts again.
  const blocks = useRef<MarkdownBlocks | undefined>(undefined)
  const committed = useRef<{ blocks: MarkdownBlocks; tailFrom?: number } | undefined>(undefined)
  const covered = useRef<CoveredMarkdown>(undefined)
  useEffect(() => {
    const visible = committed.current?.blocks
    if (coveredSource !== undefined && visible)
      covered.current = prepareCoveredMarkdown(covered.current, visible, coveredSource, renderDocument)
  }, [coveredSource])
  const before = committed.current
  const pending = covered.current?.blocks
  const resume =
    pending &&
    coveredSource === undefined &&
    text.startsWith(pending.source) &&
    (!blocks.current || pending.source.length > blocks.current.source.length)
  const firstNew =
    !streaming && !resume && before && !before.blocks.whole && text.startsWith(before.blocks.source)
      ? (before.tailFrom ?? before.blocks.sealedCount + before.blocks.open.length)
      : undefined
  blocks.current = advanceMarkdownBlocks(
    resume ? pending : blocks.current,
    text,
    firstNew === undefined ? undefined : { firstBlock: firstNew, components, urlTransform: chatUrlTransform }
  )
  const current = blocks.current
  const groups = useMemo(() => markdownBlockGroups(current), [current])
  const tailFrom =
    firstNew !== undefined && !current.whole && firstNew + 1 < current.sealedCount + current.open.length
      ? firstNew
      : undefined
  useLayoutEffect(() => {
    committed.current = { blocks: current, tailFrom }
  }, [current, tailFrom])
  useEffect(() => {
    const cache = covered.current
    if (!cache || coveredSource !== undefined) return
    if (cache.blocks) {
      // Once revealed, only the mounted sections need to survive. Release the parser checkpoint.
      covered.current = text.startsWith(cache.blocks.source) ? { sections: cache.sections } : undefined
    } else if (before && before.blocks.sealed !== current.sealed && !text.startsWith(before.blocks.source)) {
      covered.current = undefined
    }
  }, [current, coveredSource, text, before])
  const settled = useMemo(
    () => (tailFrom === undefined ? undefined : splitMarkdownTail(groups, text, tailFrom)),
    [groups, text, tailFrom]
  )
  return (
    <>
      {(settled?.prefix ?? groups).map((group, index) => {
        const first = index * MARKDOWN_BLOCK_GROUP
        const prepared = groupHasPrepared(current.preparedBlocks, first, group.length)
          ? current.preparedBlocks
          : undefined
        return (
          <MarkdownBlockGroup
            key={index}
            blocks={group}
            ready={current.whole ? undefined : covered.current?.sections}
            first={first}
            fadeWords={fadeWords}
            prepared={prepared}
          />
        )
      })}
      {settled && (
        <>
          {'\n'}
          <TerminalMarkdown
            text={settled.tail}
            markup={current.terminalTail?.firstBlock === tailFrom ? current.terminalTail?.markup : undefined}
          />
        </>
      )}
    </>
  )
}

/**
 * Renders message markdown (GitHub flavored) with the chat tokens. Once a message has
 * streamed it keeps rendering block by block, which gives the same DOM as one document.
 */
export const ChatMarkdown = memo(function ChatMarkdown({
  text,
  className,
  fadeWords,
  streaming = fadeWords,
  coveredSource
}: ChatMarkdownProps) {
  const streamed = useRef(false)
  if (streaming || fadeWords) streamed.current = true
  if (!streamed.current) return <ChatMarkdownDocument text={text} className={className} />
  return (
    <div data-slot="chat-markdown" className={cn('min-w-0 break-words', fadeWords && wordFade, className)}>
      <StreamedMarkdown text={text} fadeWords={fadeWords} streaming={streaming} coveredSource={coveredSource} />
    </div>
  )
})
