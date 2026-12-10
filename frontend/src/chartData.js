export function fieldLabel(path) {
  return JSON.parse(path).reduce((label, key) => {
    if (typeof key === 'number') return `${label}[${key}]`
    if (/^[A-Za-z_$][\w$]*$/.test(key)) return `${label}.${key}`
    return `${label}[${JSON.stringify(key)}]`
  }, '$')
}

export function numericSamples(messages) {
  return [...messages].reverse().map(message => {
    const time = Date.parse(message.received_at)
    const fields = new Map()
    if (message.truncated || message.encoding !== 'utf8' || !Number.isFinite(time)) return { time, fields }
    let root
    try { root = JSON.parse(message.payload) } catch { return { time, fields } }
    const nodes = [{ value: root, parent: null }]
    while (nodes.length) {
      const node = nodes.pop()
      if (Number.isFinite(node.value)) {
        const path = []
        for (let cursor = node; cursor.parent; cursor = cursor.parent) path.push(cursor.key)
        fields.set(JSON.stringify(path.reverse()), node.value)
      } else if (node.value && typeof node.value === 'object') {
        const array = Array.isArray(node.value)
        for (const [key, value] of Object.entries(node.value)) {
          nodes.push({ value, key: array ? Number(key) : key, parent: node })
        }
      }
    }
    return { time, fields }
  }).filter(sample => Number.isFinite(sample.time))
}

export const frame = { left: 67, right: 623, top: 16, bottom: 182 }

export function plotSeries(samplesByTopic, sources) {
  const values = []
  let timeStart = Infinity
  let timeEnd = -Infinity
  for (const { topic, path } of sources) {
    for (const sample of samplesByTopic.get(topic) ?? []) {
      const value = sample.fields.get(path)
      if (value === undefined) continue
      values.push(value)
      timeStart = Math.min(timeStart, sample.time)
      timeEnd = Math.max(timeEnd, sample.time)
    }
  }
  if (!values.length) return null
  const factor = Math.max(...values.map(Math.abs)) || 1
  const scaled = values.map(value => value / factor)
  const low = Math.min(...scaled)
  const high = Math.max(...scaled)
  const { left, right, top, bottom } = frame
  const y = value => high === low ? (bottom + top) / 2 : bottom - (value / factor - low) / (high - low) * (bottom - top)
  const x = time => timeStart === timeEnd ? (left + right) / 2 : left + (time - timeStart) / (timeEnd - timeStart) * (right - left)
  const ticks = high === low
    ? [{ y: y(values[0]), value: values[0] }]
    : [high, (low + high) / 2, low].map(value => ({ y: y(value * factor), value: value * factor }))
  const series = sources.map(({ topic, path }) => {
    let line = ''
    let continuous = false
    const points = []
    for (const sample of samplesByTopic.get(topic) ?? []) {
      const value = sample.fields.get(path)
      if (value === undefined) {
        continuous = false
        continue
      }
      const point = { x: x(sample.time), y: y(value), value, time: sample.time }
      line += `${continuous ? 'L' : 'M'}${point.x},${point.y} `
      continuous = true
      points.push(point)
    }
    return { line, points, latest: points.at(-1)?.value }
  })
  return { ticks, series, timeStart, timeEnd }
}
