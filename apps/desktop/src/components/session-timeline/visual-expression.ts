/** A numeric expression over the sliders in one visual. No property access, code or globals. */
export type VisualExpression = (inputs: ReadonlyMap<string, number>) => number

export function visualExpression(source: string, names: Set<string>): VisualExpression {
  const tokens = source.match(/[A-Za-z_]\w*|(?:\d+\.?\d*|\.\d+)|\S/g) ?? []
  if (source.length > 240 || tokens.length > 64) throw new Error('Calculation is too long.')
  let position = 0
  const take = (token: string) => {
    if (tokens[position] !== token) return false
    position++
    return true
  }
  const requireToken = (token: string) => {
    if (!take(token)) throw new Error('Incomplete calculation.')
  }
  const atom = (): VisualExpression => {
    if (take('-')) {
      const value = atom()
      return (inputs) => -value(inputs)
    }
    if (take('(')) {
      const value = sum()
      requireToken(')')
      return value
    }
    const token = tokens[position++]
    if (!token) throw new Error('Missing value.')
    if ((token === 'max' || token === 'min') && take('(')) {
      const a = sum()
      requireToken(',')
      const b = sum()
      requireToken(')')
      const fn = token === 'max' ? Math.max : Math.min
      return (inputs) => fn(a(inputs), b(inputs))
    }
    if (/^[\d.]/.test(token) && Number.isFinite(Number(token))) return () => Number(token)
    if (!names.has(token)) throw new Error('Unknown value in calculation.')
    return (inputs) => inputs.get(token) ?? NaN
  }
  const product = (): VisualExpression => {
    let result = atom()
    while (tokens[position] === '*' || tokens[position] === '/') {
      const multiply = tokens[position++] === '*'
      const left = result
      const right = atom()
      result = (inputs) => (multiply ? left(inputs) * right(inputs) : left(inputs) / right(inputs))
    }
    return result
  }
  const sum = (): VisualExpression => {
    let result = product()
    while (tokens[position] === '+' || tokens[position] === '-') {
      const add = tokens[position++] === '+'
      const left = result
      const right = product()
      result = (inputs) => (add ? left(inputs) + right(inputs) : left(inputs) - right(inputs))
    }
    return result
  }
  const expression = sum()
  if (position !== tokens.length) throw new Error('Unsupported calculation.')
  return expression
}
