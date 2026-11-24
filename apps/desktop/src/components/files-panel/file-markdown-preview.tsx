import { Checkbox } from '@/components/ui/checkbox'
import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { markdownDocumentComponents } from '@/components/session-timeline/chat-markdown'

export function FileMarkdownPreview({ text }: { text: string }) {
  return (
    <div data-slot="chat-markdown" className="min-w-0 px-4 py-3 break-words text-chat-foreground">
      <Markdown
        skipHtml
        remarkPlugins={[remarkGfm]}
        components={{
          ...markdownDocumentComponents,
          pre: ({ children }) => <pre className="overflow-auto">{children}</pre>,
          code: ({ children }) => <code className="font-mono text-chat-code">{children}</code>,
          img: ({ alt }) => <span>{alt}</span>,
          a: ({ children }) => <span>{children}</span>,
          input: ({ checked }) => (
            <Checkbox checked={checked} disabled aria-label={checked ? 'Completed task' : 'Incomplete task'} />
          )
        }}
      >
        {text}
      </Markdown>
    </div>
  )
}
