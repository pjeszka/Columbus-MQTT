<script setup>
import { computed, ref, useId } from 'vue'
import { frame, plotSeries, zoomYAxis } from './chartData.js'

const props = defineProps({
  samples: { type: Map, required: true },
  sources: { type: Array, required: true },
  labels: { type: Array, required: true },
  colors: { type: Array, required: true },
  number: { type: Number, required: true },
})
const clipId = useId()
const domain = ref(null)
const plot = computed(() => plotSeries(props.samples, props.sources, domain.value))
const numbers = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 10 })
const times = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit', second: '2-digit' })
let pinch

function zoom(scale, anchor = 0.5) {
  if (plot.value) domain.value = zoomYAxis(plot.value.domain, scale, anchor)
}

function reset() {
  domain.value = null
}

function anchorAt(svg, clientX, clientY) {
  const matrix = svg.getScreenCTM()
  if (!matrix) return 0.5
  const point = new DOMPoint(clientX, clientY).matrixTransform(matrix.inverse())
  return Math.max(0, Math.min(1, (frame.bottom - point.y) / (frame.bottom - frame.top)))
}

function wheel(event) {
  if (!event.deltaY) return
  const pixels = event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? 160 : 1)
  zoom(Math.exp(Math.max(-0.4, Math.min(0.4, pixels * 0.002))), anchorAt(event.currentTarget, event.clientX, event.clientY))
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
  if (pinch) zoom(pinch / distance, anchorAt(event.currentTarget, (first.clientX + second.clientX) / 2, (first.clientY + second.clientY) / 2))
  pinch = distance
}

function keyZoom(event) {
  if (!['+', '=', '-', '0'].includes(event.key)) return
  event.preventDefault()
  if (event.key === '0') reset()
  else zoom(event.key === '-' ? 1.25 : 0.8)
}
</script>

<template>
  <div v-if="plot" class="chart-body">
    <button v-if="domain" type="button" class="text-button chart-reset" aria-label="Reset Y-axis zoom" @click="reset">Reset Y</button>
    <svg class="chart-plot" viewBox="0 0 640 215" role="img" tabindex="0"
      :aria-label="`Chart ${number}. Scroll or pinch to zoom the Y axis. Keyboard: plus, minus, or zero to reset.`"
      @wheel.prevent="wheel" @touchstart="touch" @touchmove="touch" @touchend="touch" @touchcancel="touch"
      @keydown="keyZoom" @dblclick="reset">
      <defs><clipPath :id="clipId"><rect :x="frame.left - 3" :y="frame.top" :width="frame.right - frame.left + 6" :height="frame.bottom - frame.top" /></clipPath></defs>
      <g v-for="tick in plot.ticks" :key="tick.y">
        <line class="chart-gridline" :x1="frame.left" :x2="frame.right" :y1="tick.y" :y2="tick.y" />
        <text :x="frame.left - 7" :y="tick.y + 4" text-anchor="end">{{ numbers.format(tick.value) }}</text>
      </g>
      <line class="chart-gridline" :x1="frame.left" :x2="frame.right" :y1="frame.bottom" :y2="frame.bottom" />
      <text :x="frame.left" y="204">{{ times.format(plot.timeStart) }}</text>
      <text v-if="plot.timeStart !== plot.timeEnd" :x="frame.right" y="204" text-anchor="end">{{ times.format(plot.timeEnd) }}</text>
      <g :clip-path="`url(#${clipId})`">
        <g v-for="(series, position) in plot.series" :key="position" :class="`chart-${colors[position]}`">
          <path :d="series.line" fill="none" stroke="currentColor" stroke-width="2" vector-effect="non-scaling-stroke" />
          <circle v-for="(point, i) in series.points" :key="i" :cx="point.x" :cy="point.y" r="3" fill="currentColor">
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
