/**
 * One line of a reply without its Markdown marks. The engine cuts the line from the reply's start and
 * joins its lines, so blocks can no longer be parsed and a mark may have lost its closing half.
 */
export function plainReply(line: string): string {
  const code: string[] = []
  const before = String.raw`(^|[\s("'“‘_~[])`
  const unwrap = (text: string, mark: string) =>
    text.replace(new RegExp(String.raw`${before}${mark}(?=\S)(.+?)(?<=\S)${mark}(?!\w)`, 'gu'), '$1$2')
  // Code keeps its own characters: `__init__` and `*.ts` are names, not emphasis.
  let text = line.replace(/```\w*\s?/g, '').replace(/(`+)(.+?)(?:\1|$)/g, (_, _mark, content: string) => {
    code.push(content.trim())
    return `\uE000${code.length - 1}\uE001`
  })
  text = text
    .replace(/^(?:>\s*)+/, '')
    .replace(/^[-*+]\s+(?:\[[ xX]\]\s+)?/, '')
    .replace(/(^|\s)#{2,6}\s+|^#\s+/g, '$1')
    .replace(/!?\[([^\]]+)\]\([^)]*(?:\)|$)/g, '$1')
  for (const mark of [String.raw`\*\*`, '__', '~~', String.raw`\*`, '_']) text = unwrap(text, mark)
  return text
    .replace(new RegExp(String.raw`${before}(?:\*\*|__|~~)(?=[^\s*_/])`, 'gu'), '$1')
    .replace(/\uE000(\d+)\uE001/g, (_, index: string) => code[Number(index)] ?? '')
    .replaceAll('`', '')
    .trim()
}
