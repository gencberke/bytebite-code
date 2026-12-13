// How request rows and receipts word a question: its fallback title and each answer line.

export const questionCountLabel = (count: number) => `${count} questions`

export const questionFallbackTitle = 'Question from the agent'

/** An answer the user left empty. */
export const skippedAnswer = 'Skipped'

/** "Header: One, Two", or "Header: Skipped" when nothing was chosen or typed. */
export function questionAnswerLine(label: string, values: string[] | undefined) {
  return values ? `${label}: ${values.join(', ')}` : `${label}: ${skippedAnswer}`
}
