const outcomes = {
  working: 'Working…',
  stopping: 'Stopping…',
  interrupted: 'Interrupted',
  failed: 'Failed',
  completed: 'Completed'
}

export function turnPreviewText(
  question: string | undefined,
  answer: string | undefined,
  status: keyof typeof outcomes,
  attached: boolean
) {
  return {
    prompt: question?.trim() || (attached ? 'Attachment' : 'Turn'),
    reply: answer?.trim() || outcomes[status]
  }
}
