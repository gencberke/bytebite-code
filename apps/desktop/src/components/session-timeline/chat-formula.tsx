import katex from 'katex'

/** Use native MathML so the webview can draw the expression without loading a font bundle. */
export function ChatFormula({ expression }: { expression: HTMLElement }) {
  return (
    <div
      data-slot="chat-formula"
      className="overflow-x-auto px-3 py-2 text-chat-foreground"
      ref={(host) => {
        if (host) host.replaceChildren(expression)
      }}
    />
  )
}

export function renderFormula(code: string) {
  // User-defined macros can duplicate arguments exponentially before maxExpand fires.
  if (
    /\\(?:[egx]?def|(?:re)?newcommand|providecommand|let|futurelet|expandafter|csname|global|gdef|catcode|@)/.test(code)
  )
    throw new Error('Custom macros are not supported.')
  const expression = document.createElement('div')
  katex.render(code, expression, {
    displayMode: true,
    output: 'mathml',
    trust: false,
    throwOnError: true,
    maxSize: 20,
    maxExpand: 1000
  })
  return <ChatFormula expression={expression} />
}
