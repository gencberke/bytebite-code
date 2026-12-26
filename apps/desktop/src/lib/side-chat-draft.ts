/** What the user has not sent yet. It outlives hiding the panel, Stop and a failed answer. */
export type SideChatDraft = { text: string; quotes: { quote: string; comment: string }[] }

/** A sent quote reads as a quotation above the question, in the bubble and in Copy. */
export function quotedMessage({ text, quotes }: SideChatDraft) {
  const passages = quotes.map(({ quote, comment }) =>
    [`> ${quote.replaceAll('\n', '\n> ')}`, comment].filter(Boolean).join('\n\n')
  )
  return [...passages, text.trim()].filter(Boolean).join('\n\n')
}
