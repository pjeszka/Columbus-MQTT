export function fieldLabel(path) {
  return JSON.parse(path).reduce((label, key) => {
    if (typeof key === 'number') return `${label}[${key}]`
    if (/^[A-Za-z_$][\w$]*$/.test(key)) return `${label}.${key}`
    return `${label}[${JSON.stringify(key)}]`
  }, '$')
}

export function numericSample({ id, time, payload }) {
  const fields = new Map()
  const sample = { id, time, fields }
  if (payload === null) return sample
  let root
  try { root = JSON.parse(payload) } catch { return sample }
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
  return sample
}

export const frame = { left: 67, right: 623, top: 16, bottom: 182 }

export function plotSeries(samplesByTopic, sources, domain, bounds = frame, timeRange) {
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
  const availableTime = { start: timeStart, end: timeEnd }
  if (timeRange?.duration) {
    timeStart = timeEnd - timeRange.duration
  } else if (timeRange) {
    timeStart = timeRange.start
    timeEnd = timeRange.end
  }
  const factor = domain?.factor ?? (Math.max(...values.map(Math.abs)) || 1)
  const scaled = values.map(value => value / factor)
  const rawLow = Math.min(...scaled)
  const rawHigh = Math.max(...scaled)
  const low = domain?.low ?? (rawLow === rawHigh ? rawLow - 0.05 : rawLow)
  const high = domain?.high ?? (rawLow === rawHigh ? rawHigh + 0.05 : rawHigh)
  const { left, right, top, bottom } = bounds
  const axis = value => bottom - (value - low) / (high - low) * (bottom - top)
  const y = value => axis(Math.max(low - (high - low) * 1024, Math.min(high + (high - low) * 1024, value / factor)))
  const x = time => timeStart === timeEnd ? (left + right) / 2 : left + (time - timeStart) / (timeEnd - timeStart) * (right - left)
  const ticks = [high, (low + high) / 2, low].map(value => ({
    y: axis(value),
    value: Math.max(-Number.MAX_VALUE, Math.min(Number.MAX_VALUE, value * factor)),
  }))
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
      const point = { x: x(sample.time), y: y(value), value, time: sample.time, isolated: !continuous }
      line += `${continuous ? 'L' : 'M'}${point.x},${point.y} `
      if (continuous) points.at(-1).isolated = false
      continuous = true
      points.push(point)
    }
    const visible = points.filter(point => point.time >= timeStart && point.time <= timeEnd)
    const markers = visible.length <= 120 ? visible : visible.filter(point => point.isolated)
    return { line, points, markers, latest: points.at(-1)?.value }
  })
  return { ticks, series, timeStart, timeEnd, availableTime, domain: { factor, low, high } }
}

export function zoomYAxis({ factor, low, high }, scale, anchor) {
  const span = high - low
  const center = low + span * anchor
  const minSpan = Math.min(span, Math.max(1, Math.abs(center)) * 1e-10)
  const next = Math.max(minSpan, Math.min(20, span * scale))
  return { factor, low: center - next * anchor, high: center + next * (1 - anchor) }
}

export function nearestReading(points, time, start, end) {
  let nearest
  for (const point of points) {
    if (point.time < start || point.time > end) continue
    if (!nearest || Math.abs(point.time - time) < Math.abs(nearest.time - time)) nearest = point
  }
  return nearest
}
