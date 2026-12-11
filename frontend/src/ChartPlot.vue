<script setup>
import { computed, ref, useId, watch } from 'vue'
import { nearestReading, plotSeries, zoomYAxis } from './chartData.js'

const props = defineProps({
  samples: { type: Map, required: true },
  sources: { type: Array, required: true },
  labels: { type: Array, required: true },
  colors: { type: Array, required: true },
  number: { type: Number, required: true },
})
const clipId = useId()
const domain = ref(null)
const timeRange = ref(null)
const rangeDialog = ref(null)
const rangeMode = ref('custom')
const rangeStart = ref('')
const rangeEnd = ref('')
const rangeError = ref('')
const cursorTime = ref(null)
const pinned = ref(false)
const body = ref(null)
const width = ref(320)
const height = ref(140)
const frame = computed(() => ({
  left: Math.min(66, width.value * 0.32),
  right: Math.max(width.value - 9, width.value * 0.55),
  top: 7,
  bottom: Math.max(height.value - 21, 8),
}))
const plot = computed(() => plotSeries(props.samples, props.sources, domain.value, frame.value, timeRange.value))
watch(body, (element, _, cleanup) => {
  if (!element) return
  const observer = new ResizeObserver(([entry]) => {
    width.value = Math.max(1, entry.contentRect.width)
    height.value = Math.max(1, entry.contentRect.height)
  })
  observer.observe(element)
  cleanup(() => observer.disconnect())
})
const numbers = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 10 })
const tickNumbers = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 6 })
const times = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit', second: '2-digit' })
const pointTimes = computed(() => {
  const view = plot.value
  if (!view) return []
  return [...new Set(view.series.flatMap(series => series.points.map(point => point.time))
    .filter(time => time >= view.timeStart && time <= view.timeEnd))].sort((a, b) => a - b)
})
const inspection = computed(() => {
  const view = plot.value
  const time = cursorTime.value
  if (!view || time === null || time < view.timeStart || time > view.timeEnd) return null
  const readings = view.series.map((series, index) => ({
    index, point: nearestReading(series.points, time, view.timeStart, view.timeEnd),
  })).filter(reading => reading.point)
  return { time, x: view.timeStart === view.timeEnd ? (frame.value.left + frame.value.right) / 2
    : frame.value.left + (time - view.timeStart) / (view.timeEnd - view.timeStart) * (frame.value.right - frame.value.left), readings }
})
const readingTime = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', second: '2-digit', fractionalSecondDigits: 3 })

function localTimeInput(timestamp) {
  const date = new Date(timestamp)
  return new Date(timestamp - date.getTimezoneOffset() * 60000).toISOString().slice(0, -1)
}

function openRange() {
  if (!plot.value) return
  rangeMode.value = timeRange.value?.duration ?? 'custom'
  rangeStart.value = localTimeInput(plot.value.timeStart)
  rangeEnd.value = localTimeInput(Math.max(plot.value.timeStart + 1, plot.value.timeEnd))
  rangeError.value = ''
  rangeDialog.value.showModal()
}

function applyRange() {
  if (rangeMode.value !== 'custom') {
    timeRange.value = { duration: rangeMode.value }
    clearInspection()
    rangeDialog.value.close()
    return
  }
  const start = Date.parse(rangeStart.value)
  const end = Date.parse(rangeEnd.value)
  if (!Number.isFinite(start) || !Number.isFinite(end) || start >= end) {
    rangeError.value = 'End time must be after start time.'
    return
  }
  timeRange.value = { start, end }
  clearInspection()
  rangeDialog.value.close()
}

function resetTime() {
  timeRange.value = null
  clearInspection()
  rangeDialog.value.close()
}

function clearInspection() {
  pinned.value = false
  cursorTime.value = null
}

function inspectAt(event) {
  if (!plot.value || !pointTimes.value.length) return
  const point = svgPoint(event.currentTarget, event.clientX, event.clientY)
  if (!point) return
  const { left, right, top, bottom } = frame.value
  if (point.x < left || point.x > right || point.y < top || point.y > bottom) return
  const { timeStart, timeEnd } = plot.value
  const time = timeStart + (point.x - left) / (right - left) * (timeEnd - timeStart)
  cursorTime.value = pointTimes.value.reduce((best, sample) => Math.abs(sample - time) < Math.abs(best - time) ? sample : best)
}

function selectReading(event) {
  if (ignoreClick) return
  if (pinned.value) clearInspection()
  else {
    inspectAt(event)
    pinned.value = cursorTime.value !== null
  }
}

const dragging = ref(false)
let drag
let pinch
let ignoreClick = false

function zoom(scale, anchor = 0.5) {
  if (plot.value) domain.value = zoomYAxis(plot.value.domain, scale, anchor)
}

function reset() {
  domain.value = null
}

function svgPoint(svg, clientX, clientY) {
  const matrix = svg.getScreenCTM()
  return matrix ? new DOMPoint(clientX, clientY).matrixTransform(matrix.inverse()) : null
}

function axisPosition(svg, clientX, clientY) {
  const point = svgPoint(svg, clientX, clientY)
  if (!point) return 0.5
  return (frame.value.bottom - point.y) / (frame.value.bottom - frame.value.top)
}

function wheel(event) {
  if (!event.deltaY) return
  const pixels = event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? 160 : 1)
  zoom(Math.exp(Math.max(-0.4, Math.min(0.4, pixels * 0.002))), Math.max(0, Math.min(1, axisPosition(event.currentTarget, event.clientX, event.clientY))))
}

function pan(range, fraction) {
  const offset = (range.high - range.low) * fraction
  domain.value = { ...range, low: range.low + offset, high: range.high + offset }
}

function startDrag(event) {
  ignoreClick = false
  if (event.pointerType === 'touch' || event.button !== 0 || drag || !plot.value) return
  const svg = event.currentTarget
  drag = { id: event.pointerId, start: axisPosition(svg, event.clientX, event.clientY), range: plot.value.domain }
  svg.setPointerCapture(event.pointerId)
}

function moveDrag(event) {
  if (drag?.id !== event.pointerId) {
    if (event.pointerType !== 'touch' && !pinned.value) inspectAt(event)
    return
  }
  const offset = drag.start - axisPosition(event.currentTarget, event.clientX, event.clientY)
  if (offset === 0 && !dragging.value) return
  ignoreClick = true
  clearInspection()
  dragging.value = true
  pan(drag.range, offset)
}

function endDrag(event) {
  if (drag?.id !== event.pointerId) return
  drag = undefined
  dragging.value = false
}

function touch(event) {
  if (event.touches.length !== 2) {
    pinch = undefined
    return
  }
  if (event.cancelable) event.preventDefault()
  ignoreClick = true
  clearInspection()
  const [first, second] = event.touches
  const distance = Math.hypot(first.clientX - second.clientX, first.clientY - second.clientY)
  if (distance < 1) return
  const center = axisPosition(event.currentTarget, (first.clientX + second.clientX) / 2, (first.clientY + second.clientY) / 2)
  if (pinch && plot.value) {
    const range = plot.value.domain
    const anchor = Math.max(0, Math.min(1, pinch.center))
    const resized = zoomYAxis(range, pinch.distance / distance, anchor)
    pan(resized, pinch.center - center)
  }
  pinch = { distance, center }
}

function keyZoom(event) {
  if (event.key === 'Escape') {
    clearInspection()
    return
  }
  if (['ArrowLeft', 'ArrowRight'].includes(event.key) && pointTimes.value.length) {
    event.preventDefault()
    const index = pointTimes.value.indexOf(cursorTime.value)
    const next = index < 0 ? 0 : Math.max(0, Math.min(pointTimes.value.length - 1, index + (event.key === 'ArrowRight' ? 1 : -1)))
    cursorTime.value = pointTimes.value[next]
    pinned.value = true
    return
  }
  if (!['+', '=', '-', '0', 'ArrowUp', 'ArrowDown'].includes(event.key)) return
  event.preventDefault()
  if (event.key === '0') reset()
  else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
    if (plot.value) pan(plot.value.domain, event.key === 'ArrowUp' ? 0.1 : -0.1)
  } else zoom(event.key === '-' ? 1.25 : 0.8)
}
</script>

<template>
  <slot name="header" :zoomed="Boolean(domain)" :reset="reset" :open-range="openRange" :has-data="Boolean(plot)"></slot>
  <div v-if="plot" ref="body" class="chart-body">
    <svg class="chart-plot" :class="{ dragging }" :viewBox="`0 0 ${width} ${height}`" role="img" tabindex="0"
      :aria-label="`Chart ${number}. Scroll or pinch to zoom the Y axis. Drag vertically with a mouse or two fingers to pan. Hover or tap to inspect readings. Left and right arrows step through readings. Keyboard: plus or minus to zoom, arrows to pan, zero to reset.`"
      @wheel.prevent="wheel" @touchstart="touch" @touchmove="touch" @touchend="touch" @touchcancel="touch"
      @pointerdown="startDrag" @pointermove="moveDrag" @lostpointercapture="endDrag"
      @keydown="keyZoom" @dblclick="reset" @click="selectReading" @pointerleave="!pinned && clearInspection()">
      <defs><clipPath :id="clipId"><rect :x="frame.left - 3" :y="frame.top" :width="frame.right - frame.left + 6" :height="frame.bottom - frame.top" /></clipPath></defs>
      <g v-for="tick in plot.ticks" :key="tick.y">
        <line class="chart-gridline" :x1="frame.left" :x2="frame.right" :y1="tick.y" :y2="tick.y" />
        <text :x="frame.left - 7" :y="tick.y + 4" text-anchor="end">{{ tickNumbers.format(tick.value) }}</text>
      </g>
      <line class="chart-gridline" :x1="frame.left" :x2="frame.right" :y1="frame.bottom" :y2="frame.bottom" />
      <text :x="frame.left" :y="frame.bottom + 15">{{ times.format(plot.timeStart) }}</text>
      <text v-if="plot.timeStart !== plot.timeEnd" :x="frame.right" :y="frame.bottom + 15" text-anchor="end">{{ times.format(plot.timeEnd) }}</text>
      <line v-if="inspection" class="chart-cursor" :x1="inspection.x" :x2="inspection.x" :y1="frame.top" :y2="frame.bottom" />
      <g :clip-path="`url(#${clipId})`">
        <g v-for="(series, position) in plot.series" :key="position" :class="`chart-${colors[position]}`">
          <path :d="series.line" fill="none" stroke="currentColor" stroke-width="2" vector-effect="non-scaling-stroke" />
          <circle v-for="(point, i) in series.markers" :key="i" :cx="point.x" :cy="point.y" r="2.5" fill="currentColor">
            <title>{{ labels[position] }} · {{ numbers.format(point.value) }} · {{ times.format(point.time) }}</title>
          </circle>
        </g>
      </g>
    </svg>
    <div v-if="inspection?.readings.length" class="chart-readings"
      :class="{ 'chart-readings-left': inspection.x > width / 2 }">
      <strong>{{ readingTime.format(inspection.time) }}</strong>
      <ul>
        <li v-for="{ index, point } in inspection.readings" :key="index" :class="`chart-${colors[index]}`" :title="labels[index]">
          <span>{{ labels[index] }}</span><b>{{ numbers.format(point.value) }}</b>
          <time v-if="point.time !== inspection.time">{{ readingTime.format(point.time) }}</time>
        </li>
      </ul>
    </div>
  </div>
  <p v-else class="chart-empty">Waiting for numeric values from the selected fields.</p>
  <ul class="chart-legend">
    <li v-for="(label, position) in labels" :key="label" :class="`chart-${colors[position]}`" :title="label">
      <i></i><span>{{ label }}</span>
      <strong v-if="plot?.series[position].latest !== undefined">{{ numbers.format(plot.series[position].latest) }}</strong>
    </li>
  </ul>
  <dialog ref="rangeDialog" class="settings-dialog" aria-label="Chart time range">
    <form @submit.prevent="applyRange">
      <div class="dialog-heading"><h2>Chart time range</h2></div>
      <div class="form-fields">
        <p v-if="plot">Available data from {{ readingTime.format(plot.availableTime.start) }} to {{ readingTime.format(plot.availableTime.end) }}</p>
        <label>Window<select v-model="rangeMode" @change="rangeError = ''">
          <option value="custom">Custom dates</option>
          <option :value="60_000">Last minute</option>
          <option :value="5 * 60_000">Last 5 minutes</option>
          <option :value="15 * 60_000">Last 15 minutes</option>
          <option :value="30 * 60_000">Last 30 minutes</option>
        </select></label>
        <template v-if="rangeMode === 'custom'">
          <label>Start time<input v-model="rangeStart" required type="datetime-local" step="0.001"></label>
          <label>End time<input v-model="rangeEnd" required type="datetime-local" step="0.001"></label>
        </template>
        <p v-if="rangeError" role="alert">{{ rangeError }}</p>
      </div>
      <div class="dialog-footer">
        <button type="button" class="button secondary" @click="resetTime">Fit available data</button>
        <button type="button" class="button secondary" @click="rangeDialog.close()">Cancel</button>
        <button class="button primary">Apply</button>
      </div>
    </form>
  </dialog>
</template>
