// Tool output as a terminal or an editor would show it. The saved text stays literal, so Copy
// still gives exactly what the provider returned.

/** Longest JSON laid out for reading; a larger body stays as it came. */
const JSON_LIMIT = 256 * 1024
/** Deeper nesting is mostly indentation. */
const JSON_DEPTH = 32

const escapes =
  /\u001b(?:\[[0-?]*[ -/]*[@-~]|\][^\u0007\u001b\n]*(?:\u0007|\u001b\\)|[PX^_][^\u001b\n]*\u001b\\|[ -/]*[0-OQ-WYZ\\`-~])/g
/** A sequence whose end has not streamed in yet. */
const openEscape = /\u001b(?:\[[0-?]*[ -/]*|\][^\u0007\u001b\n]*|[PX^_][^\u001b\n]*)?$/

/** The line a terminal leaves after its carriage returns, such as a progress bar's last state. */
function settledLine(line: string) {
  if (!line.includes('\r')) return line
  // A single return at the end belongs to the line break.
  const ending = line.endsWith('\r') ? '\r' : ''
  const states = line.split('\r').filter(Boolean)
  return states.length > 1 ? states.at(-1)! + ending : line
}

/** Output without color codes, cursor movement or the earlier states of a rewritten line. */
export function terminalText(output: string) {
  let text = output
  if (text.includes('\u001b')) text = text.replace(escapes, '').replace(openEscape, '').replaceAll('\u001b', '')
  if (text.includes('\b')) {
    const kept: string[] = []
    for (const char of text)
      if (char !== '\b') kept.push(char)
      else if (kept.length && kept.at(-1) !== '\n') kept.pop()
    text = kept.join('')
  }
  if (!/\r(?!\n|$)/.test(text)) return text
  return text.split('\n').map(settledLine).join('\n')
}

/** Compact JSON on indented lines, with every value kept as it was written. Other text is returned as is. */
export function readableJson(text: string) {
  const source = text.trim()
  if (source.length > JSON_LIMIT || !/^[[{]/.test(source) || source.includes('\n')) return text
  try {
    JSON.parse(source)
  } catch {
    return text
  }
  // Parsing and printing again would round long numbers, so only the spacing changes.
  let depth = 0
  let result = ''
  const line = () => '\n' + '  '.repeat(depth)
  for (const [token] of source.matchAll(/"(?:[^"\\]|\\.)*"|[{[]\s*[}\]]|[{}[\],:]|[^\s"{}[\],:]+/g)) {
    if (token === '{' || token === '[') {
      if (++depth > JSON_DEPTH) return text
      result += token + line()
    } else if (token === '}' || token === ']') {
      depth--
      result += line() + token
    } else if (token === ',') result += token + line()
    else if (token === ':') result += ': '
    else result += token
  }
  return result
}
