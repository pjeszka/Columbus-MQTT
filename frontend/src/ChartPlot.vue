<script setup>
import { computed, ref, useId, watch } from 'vue'
import { plotSeries, zoomYAxis } from './chartData.js'

const props = defineProps({
  samples: { type: Map, required: true },
  sources: { type: Array, required: true },
  labels: { type: Array, required: true },
  colors: { type: Array, required: true },
  number: { type: Number, required: true },
})
const clipId = useId()
const domain = ref(null)
const body = ref(null)
const width = ref(320)
const height = ref(140)
const frame = computed(() => ({
  left: Math.min(66, width.value * 0.32),
  right: Math.max(width.value - 9, width.value * 0.55),
  top: 7,
  bottom: Math.max(height.value - 21, 8),
}))
const plot = computed(() => plotSeries(props.samples, props.sources, domain.value, frame.value))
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
const dragging = ref(false)
let drag
let pinch

function zoom(scale, anchor = 0.5) {
  if (plot.value) domain.value = zoomYAxis(plot.value.domain, scale, anchor)
}

function reset() {
  domain.value = null
}

function axisPosition(svg, clientX, clientY) {
  const matrix = svg.getScreenCTM()
  if (!matrix) return 0.5
  const point = new DOMPoint(clientX, clientY).matrixTransform(matrix.inverse())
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
  if (event.pointerType === 'touch' || event.button !== 0 || drag || !plot.value) return
  const svg = event.currentTarget
  drag = { id: event.pointerId, start: axisPosition(svg, event.clientX, event.clientY), range: plot.value.domain }
  svg.setPointerCapture(event.pointerId)
}

function moveDrag(event) {
  if (drag?.id !== event.pointerId) return
  const offset = drag.start - axisPosition(event.currentTarget, event.clientX, event.clientY)
  if (offset === 0 && !dragging.value) return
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
  if (!['+', '=', '-', '0', 'ArrowUp', 'ArrowDown'].includes(event.key)) return
  event.preventDefault()
  if (event.key === '0') reset()
  else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
    if (plot.value) pan(plot.value.domain, event.key === 'ArrowUp' ? 0.1 : -0.1)
  } else zoom(event.key === '-' ? 1.25 : 0.8)
}
</script>

<template>
  <slot name="header" :zoomed="Boolean(domain)" :reset="reset"></slot>
  <div v-if="plot" ref="body" class="chart-body">
    <svg class="chart-plot" :class="{ dragging }" :viewBox="`0 0 ${width} ${height}`" role="img" tabindex="0"
      :aria-label="`Chart ${number}. Scroll or pinch to zoom the Y axis. Drag vertically with a mouse or two fingers to pan. Keyboard: plus or minus to zoom, arrows to pan, zero to reset.`"
      @wheel.prevent="wheel" @touchstart="touch" @touchmove="touch" @touchend="touch" @touchcancel="touch"
      @pointerdown="startDrag" @pointermove="moveDrag" @lostpointercapture="endDrag"
      @keydown="keyZoom" @dblclick="reset">
      <defs><clipPath :id="clipId"><rect :x="frame.left - 3" :y="frame.top" :width="frame.right - frame.left + 6" :height="frame.bottom - frame.top" /></clipPath></defs>
      <g v-for="tick in plot.ticks" :key="tick.y">
        <line class="chart-gridline" :x1="frame.left" :x2="frame.right" :y1="tick.y" :y2="tick.y" />
        <text :x="frame.left - 7" :y="tick.y + 4" text-anchor="end">{{ tickNumbers.format(tick.value) }}</text>
      </g>
      <line class="chart-gridline" :x1="frame.left" :x2="frame.right" :y1="frame.bottom" :y2="frame.bottom" />
      <text :x="frame.left" :y="frame.bottom + 15">{{ times.format(plot.timeStart) }}</text>
      <text v-if="plot.timeStart !== plot.timeEnd" :x="frame.right" :y="frame.bottom + 15" text-anchor="end">{{ times.format(plot.timeEnd) }}</text>
      <g :clip-path="`url(#${clipId})`">
        <g v-for="(series, position) in plot.series" :key="position" :class="`chart-${colors[position]}`">
          <path :d="series.line" fill="none" stroke="currentColor" stroke-width="2" vector-effect="non-scaling-stroke" />
          <circle v-for="(point, i) in series.points" :key="i" :cx="point.x" :cy="point.y" r="2.5" fill="currentColor">
            <title>{{ labels[position] }} · {{ numbers.format(point.value) }} · {{ times.format(point.time) }}</title>
          </circle>
        </g>
      </g>
    </svg>
  </div>
  <p v-else class="chart-empty">Waiting for numeric values from the selected fields.</p>
  <ul class="chart-legend">
    <li v-for="(label, position) in labels" :key="label" :class="`chart-${colors[position]}`" :title="label">
      <i></i><span>{{ label }}</span>
      <strong v-if="plot?.series[position].latest !== undefined">{{ numbers.format(plot.series[position].latest) }}</strong>
    </li>
  </ul>
</template>
