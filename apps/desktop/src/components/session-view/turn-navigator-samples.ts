// A single design discussion, in transcript order.
export const turns = [
  {
    prompt: 'Where do we lose the reading position?',
    reply:
      'The transcript moves when older messages arrive above the visible conversation. The same thing happens when an image finishes loading.',
    progress: 'Tracing the scroll handler and image load events.',
    duration: '14s'
  },
  {
    prompt: 'Can we keep the first visible message in place?',
    reply:
      'Yes. Remember the message and its distance from the top of the panel. After the layout changes, restore that distance.',
    progress: 'Checking the position before and after a history update.',
    duration: '9s'
  },
  {
    prompt: 'What if the message is taller than the window?',
    reply:
      'Anchor the visible paragraph inside the message. That keeps the reader on the same line even when a code block above it expands.',
    progress: 'Testing a reply that spans three screens.',
    duration: '12s'
  },
  {
    prompt: 'Keep the composer visible while I scroll.',
    reply:
      'The composer stays at the foot of the panel. The last reply has enough space below it to clear the composer, including when the draft wraps.',
    progress: 'Checking the bottom inset with a multiline draft.',
    duration: '28s'
  },
  {
    prompt: 'How should we handle incoming replies?',
    reply:
      'Follow the reply while the reader is at the end. As soon as they scroll up, keep their place and show the shortcut back to the latest message.',
    progress: 'Comparing live updates at the end and halfway through the conversation.',
    duration: '18s'
  },
  {
    prompt: 'What happens when I expand a tool run?',
    reply:
      'The disclosure stays under your pointer. The details open below it, so you can read the output and collapse the same row without searching for it.',
    progress: 'Measuring the disclosure before and after expansion.',
    duration: '11s'
  },
  {
    prompt: 'Check the keyboard flow too.',
    reply:
      'Tab reaches the conversation controls in reading order. Enter opens the selected row. Escape dismisses a preview without moving the transcript.',
    progress: 'Checking Tab, Enter and Escape in the transcript.',
    duration: '32s'
  },
  {
    prompt: 'How do I get back to an earlier question?',
    reply:
      'Use the marks along the left edge. Each one represents a question and its reply. Hover over a mark to read a preview, then click to bring that question into view.',
    progress: 'Reviewing the navigation controls.',
    duration: '8s'
  },
  {
    prompt: 'Summarize the reading experience.',
    reply: 'You can move through a long conversation without losing your place.',
    detail:
      '## Reading earlier replies\n\nThe bright mark follows the turn you’re reading. The other marks stay quiet until you move the pointer over them.\n\n## Returning to the conversation\n\nChoose **Jump to latest** to catch up. The conversation will follow new replies again once you reach the end.',
    progress: 'Collecting the reading and follow behavior.',
    duration: '16s'
  }
]
