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
import Markdown, { defaultUrlTransform, type Components, type ExtraProps, type UrlTransform } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { cn } from '@/lib/class-names'
import { fileNameOf } from '@/lib/path-names'
import { prepareCoveredMarkdown, type CoveredMarkdown } from './covered-markdown'
import { CanvasTable, CanvasTableCell, CanvasTableHeaderCell } from './canvas-table'
import { ChatAudio, ChatAudioContext } from './chat-audio'
import { ChatCodeBlock } from './chat-code-block'
import { ChatPage, OpenPageContext } from './chat-page'
import { ChatImageContext, ChatWorkspaceImage } from './chat-workspace-image'
import {
  fileDestinations,
  fileReferenceLabel,
  OpenFileContext,
  parseFileHref,
  parsePathWithLine,
  windowsDrivePath,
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

// Context also reaches the pre-parsed terminal tail and sections prepared under Settings.
// Only the few components with a richer settled state subscribe to this change.
const RichReply = createContext(false)

// Headings and tables keep the size and line of the text around them (STYLEGUIDE, Chat surface):
// weight and spacing set a heading apart, not size.
// ui-check-ignore font-weight: an author's Markdown emphasis
const heading = 'mt-4 mb-2 font-semibold text-chat-foreground-strong first:mt-0'

type MarkdownElement = NonNullable<ExtraProps['node']>

/** A lone workspace file link, with or without emphasis around it. */
function linkedFile(element: MarkdownElement | undefined): string | undefined {
  while (element) {
    if (element.tagName === 'a') {
      const { href } = element.properties
      const reference = parseFileHref(typeof href === 'string' ? href : undefined)
      return reference && reference.line === undefined ? reference.path : undefined
    }
    if (element.tagName !== 'p' && element.tagName !== 'strong' && element.tagName !== 'em') return undefined
    const children: MarkdownElement['children'] = element.children.filter(
      (child) => child.type !== 'text' || child.value.trim()
    )
    const child = children.length === 1 ? children[0] : undefined
    if (child?.type !== 'element') return undefined
    element = child
  }
}

/** The one recording a paragraph links, beside nothing but symbols such as an emoji and the file's own path in code. */
function linkedRecording(paragraph: MarkdownElement | undefined): string | undefined {
  let recording: string | undefined
  const paths: string[] = []
  for (const child of paragraph?.children ?? []) {
    if (child.type === 'text' && /[\p{L}\p{N}]/u.test(child.value)) return undefined
    if (child.type !== 'element' || child.tagName === 'br') continue
    if (child.tagName === 'code' && child.children[0]?.type === 'text') {
      paths.push(child.children[0].value)
      continue
    }
    const file = linkedFile(child)
    if (recording || !file || !/\.(mp3|wav|m4a)$/i.test(file)) return undefined
    recording = file
  }
  if (!recording || !paths.length) return recording
  const name = fileNameOf(recording)
  const drivePath = windowsDrivePath.test(recording) ? recording.replaceAll('\\', '/') : undefined
  for (const path of paths) {
    if (path === name || path === recording) continue
    if (!drivePath || path.replaceAll('\\', '/') !== drivePath) return undefined
  }
  return recording
}

function MarkdownParagraph({ node, ...props }: ComponentProps<'p'> & ExtraProps) {
  const enhance = useContext(RichReply)
  const canOpenPage = !!useContext(OpenPageContext)
  const canPlay = !!useContext(ChatAudioContext)
  const file = enhance && canOpenPage ? linkedFile(node) : undefined
  if (file && /\.html?$/i.test(file)) return <ChatPage path={file}>{props.children}</ChatPage>
  const recording = enhance && canPlay ? linkedRecording(node) : undefined
  if (recording) return <ChatAudio path={recording}>{props.children}</ChatAudio>
  return <p className="my-4 first:mt-0 last:mb-0" {...props} />
}

export const markdownDocumentComponents: Components = {
  p: MarkdownParagraph,
  ul: ({ node: _node, ...props }) => <ul className="my-2 ml-6 list-disc space-y-1 [li_&]:my-1" {...props} />,
  ol: ({ node: _node, ...props }) => <ol className="my-2 ml-6 list-decimal space-y-1 [li_&]:my-1" {...props} />,
  h1: ({ node: _node, ...props }) => <h3 className={heading} {...props} />,
  h2: ({ node: _node, ...props }) => <h3 className={heading} {...props} />,
  h3: ({ node: _node, ...props }) => <h4 className={heading} {...props} />,
  strong: ({ node: _node, ...props }) => (
    // ui-check-ignore font-weight: an author's Markdown emphasis
    <strong className="font-semibold text-chat-foreground-strong" {...props} />
  ),
  img: ({ src, alt }) => <MarkdownImage src={typeof src === 'string' ? src : undefined} alt={alt} />,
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
        <InsideLink.Provider value>{children}</InsideLink.Provider>
      </a>
    )
  },
  blockquote: ({ node: _node, ...props }) => (
    <blockquote className="my-2 border-l-2 pl-3 text-chat-foreground-faint" {...props} />
  ),
  table: ({ node, ...props }) => <CanvasTable node={node} enhance={useContext(RichReply)} {...props} />,
  th: ({ node: _node, ...props }) => <CanvasTableHeaderCell {...props} />,
  td: ({ node: _node, ...props }) => <CanvasTableCell {...props} />,
  pre: ({ children }) => <>{children}</>,
  code: ({ node: _node, className, children, ...props }: ComponentProps<'code'> & { node?: unknown }) => {
    const enhance = useContext(RichReply)
    const insideLink = useContext(InsideLink)
    const language = /language-(\S+)/.exec(className ?? '')?.[1]
    const text = String(children ?? '')
    // Fenced blocks end with a newline or carry a language; inline code does neither.
    if (language || text.endsWith('\n')) {
      return <ChatCodeBlock code={text.replace(/\n$/, '')} language={language} enhance={enhance} />
    }
    // Inside a file link already, so no button nests in another.
    const reference = insideLink ? undefined : parsePathWithLine(text)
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
  if (key === 'src' && node.tagName === 'img') return url
  if (key !== 'href' || node.tagName !== 'a') return defaultUrlTransform(url)
  if (parseFileHref(url)) return url
  return /^\s*(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(url) ? defaultUrlTransform(url) : ''
}

const InsideLink = createContext(false)

function MarkdownImage({ src, alt }: { src?: string; alt?: string }) {
  return useContext(InsideLink) ? <span>{alt || 'Image'}</span> : <ChatWorkspaceImage src={src} alt={alt} />
}

const linkClass =
  'break-words text-chat-link underline decoration-chat-link/40 underline-offset-4 hover:decoration-chat-link'

function FileLink({ reference, children }: { reference: FileReference; children: ReactNode }) {
  const openFile = useContext(OpenFileContext)
  const label = fileReferenceLabel(reference)
  const title = openFile && `Open ${label} ${fileDestinations[openFile.destination]}`
  return (
    // ui-check-ignore raw-button: a link inside a sentence; it wraps with the text, which no control shape does
    <button
      type="button"
      data-slot="chat-file-link"
      title={title ?? label}
      aria-label={openFile ? title : undefined}
      disabled={!openFile}
      onClick={() => openFile?.open(reference)}
      className={cn(
        linkClass,
        'cursor-pointer rounded-xs text-left transition-control focus-ring disabled:cursor-default'
      )}
    >
      <InsideLink.Provider value>{children}</InsideLink.Provider>
    </button>
  )
}

type ChatMarkdownProps = {
  text: string
  className?: string
  enhance?: boolean
  workspaceImages?: boolean
  /** The reply is still arriving: render it block by block, so each update parses only what can change. */
  streaming?: boolean
  /** Latest source received while Settings holds the displayed text still. */
  coveredSource?: string
}

const remarkPlugins = [remarkGfm]
const renderDocument = (text: string) =>
  Markdown({ children: text, remarkPlugins, components: markdownDocumentComponents, urlTransform: chatUrlTransform })
/** Parses only when its text changes, and not at all when the boundary parse already did. */
const MarkdownSource = memo(function MarkdownSource({
  text,
  prepared
}: {
  text: string
  prepared?: PreparedMarkdownBlock
}) {
  const node = prepared?.node
  const child = node?.type === 'paragraph' && node.children?.length === 1 ? node.children[0] : undefined
  const line =
    child?.type === 'text' && typeof child.value === 'string' && !/[\r\n]/.test(child.value) ? child.value : undefined
  // Keep the renderer selected when the block mounts. An open paragraph may
  // later gain inline Markdown, and switching renderers would replace its DOM.
  const [completeOnMount] = useState(() => line !== undefined && /\r?\n[ \t]*\r?\n$/.test(text))
  if (completeOnMount && line !== undefined) {
    return <MarkdownParagraph>{line}</MarkdownParagraph>
  }
  return (
    <Markdown
      remarkPlugins={prepared ? [[restoreParsedMarkdownBlock, prepared]] : remarkPlugins}
      components={markdownDocumentComponents}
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
export function ChatMarkdownDocument({ text, className }: ChatMarkdownProps) {
  // CommonMark drops indentation on continuation lines of a single paragraph.
  // Only use this spelling after ruling out blank lines, markup and hard breaks.
  // The Markdown fallback and Copy always receive the original source.
  const candidate = text.includes('\t') ? text.replaceAll('\n\t', '\n') : text
  const plain =
    /^[\p{L}\p{N}\p{Extended_Pictographic}]/u.test(candidate) &&
    !/[^\p{L}\p{M}\p{N}\p{Extended_Pictographic} ,.!?'’"\n]/u.test(candidate) &&
    !/www\.|^\d+\.| \n|\n[ \n]/im.test(candidate)
  const paragraph = plain ? candidate.trimEnd() : undefined
  return (
    <div data-slot="chat-markdown" className={cn('min-w-0 break-words', className)}>
      {paragraph ? <MarkdownParagraph>{paragraph}</MarkdownParagraph> : <MarkdownSource text={text} />}
    </div>
  )
}

/**
 * One top-level block, rendered again only when its own text changes. The newline before it
 * is the one a whole-document render puts between top-level blocks, so both give the same DOM.
 * The boundary parse that found the block hands over its parsed node, so a changed block is
 * not parsed a second time.
 */
const MarkdownBlock = memo(
  function MarkdownBlock({
    text,
    separated,
    prepared
  }: {
    text: string
    separated: boolean
    prepared?: PreparedMarkdownBlock
  }) {
    return (
      <>
        {separated && '\n'}
        <MarkdownSource text={text} prepared={prepared} />
      </>
    )
  },
  (previous, next) => previous.text === next.text && previous.separated === next.separated
)

/** A run of blocks, rendered again only when one of them or its parsed nodes change. */
const MarkdownBlockGroup = memo(
  function MarkdownBlockGroup({
    blocks,
    first,
    ready,
    prepared
  }: {
    blocks: string[]
    first: number
    ready?: CoveredMarkdown['sections']
    prepared?: ReadonlyMap<number, PreparedMarkdownBlock>
  }) {
    const children = []
    for (let offset = 0; offset < blocks.length;) {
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
          <MarkdownBlock key={index} text={blocks[offset]!} separated={index > 0} prepared={prepared?.get(index)} />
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
function StreamedMarkdown({ text, streaming, coveredSource }: ChatMarkdownProps) {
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
    firstNew === undefined
      ? undefined
      : { firstBlock: firstNew, components: markdownDocumentComponents, urlTransform: chatUrlTransform }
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
  streaming,
  coveredSource,
  enhance = false,
  workspaceImages
}: ChatMarkdownProps) {
  const imageSource = useContext(ChatImageContext)
  const streamed = useRef(false)
  if (streaming) streamed.current = true
  return (
    <ChatImageContext.Provider value={workspaceImages ? imageSource : undefined}>
      <RichReply.Provider value={enhance && !streaming}>
        {streamed.current ? (
          <div data-slot="chat-markdown" className={cn('min-w-0 break-words', className)}>
            <StreamedMarkdown text={text} streaming={streaming} coveredSource={coveredSource} />
          </div>
        ) : (
          <ChatMarkdownDocument text={text} className={className} />
        )}
      </RichReply.Provider>
    </ChatImageContext.Provider>
  )
})
