// Tokenize validated JSON so formatting preserves number precision and escape sequences.
export function jsonTokens(text) {
  return [...text.matchAll(/"(?:[^"\\]|\\.)*"|[{}\[\]:,]|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null|\s+/gs)]
    .map(([value]) => ({ value, type: tokenType(value) }))
    .map((token, index, tokens) => {
      if (token.type !== 'string') return token
      const next = tokens[index + 1]?.type === 'space' ? tokens[index + 2] : tokens[index + 1]
      return next?.value === ':' ? { ...token, type: 'key' } : token
    })
}

function tokenType(value) {
  if (value.startsWith('"')) return 'string'
  if (value === 'null') return 'null'
  if (value === 'true' || value === 'false') return 'boolean'
  if (/^-?\d/.test(value)) return 'number'
  return /^\s/.test(value) ? 'space' : 'punctuation'
}

export function formatJson(tokens) {
  const compact = tokens.filter(token => token.type !== 'space')
  let depth = 0
  const newline = () => ({ value: '\n' + '  '.repeat(depth), type: 'space' })
  return compact.flatMap((token, index) => {
    switch (token.value) {
      case '{':
      case '[':
        depth += 1
        return /^[}\]]$/.test(compact[index + 1]?.value) ? [token] : [token, newline()]
      case '}':
      case ']':
        depth -= 1
        return /^[{\[]$/.test(compact[index - 1]?.value) ? [token] : [newline(), token]
      case ',':
        return [token, newline()]
      case ':':
        return [token, { value: ' ', type: 'space' }]
      default:
        return [token]
    }
  })
}

// Keep numeric literals untouched and bound the indentation cost for deeply nested documents.
export function formatLargeJson(text) {
  let depth = 0
  const indent = () => '\n' + '  '.repeat(Math.min(depth, 16))
  return text.replace(/"(?:[^"\\]|\\.)*"|[{}\[\]:,]|\s+/gs, (part) => {
    if (/^\s/.test(part)) return ''
    switch (part) {
      case '{':
      case '[':
        depth += 1
        return part + indent()
      case '}':
      case ']':
        depth -= 1
        return indent() + part
      case ',':
        return part + indent()
      case ':':
        return ': '
      default:
        return part
    }
  }).replace(/([\[{])\n[ \t]*\n([ \t]*[}\]])/g, '$1$2')
}

// Scan from the document start so a page beginning inside a string keeps its color.
export function highlightJsonPage(text, start, end) {
  const spans = []
  function add(from, to, type) {
    const value = text.slice(Math.max(from, start), Math.min(to, end))
    if (!value) return
    const last = spans.at(-1)
    if (last?.type === type) last.value += value
    else spans.push({ value, type })
  }

  let previous = start
  const tokens = /"(?:[^"\\]|\\.)*"|[{}\[\]:,]|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null/gs
  for (const token of text.matchAll(tokens)) {
    const from = token.index
    if (from >= end) break
    const to = from + token[0].length
    if (to <= start) continue
    if (from > previous) add(previous, from, 'space')
    let type = tokenType(token[0])
    if (type === 'string') {
      let next = to
      while (/\s/.test(text[next] ?? '')) next++
      if (text[next] === ':') type = 'key'
    }
    add(from, to, type)
    previous = to
  }
  if (previous < end) add(previous, end, 'space')
  return spans
}
