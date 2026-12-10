<script setup>
import { computed, ref, watch } from 'vue'
import { ChartNoAxesCombined, Pencil, Plus, Trash2 } from '@lucide/vue'
import { fieldLabel, frame, numericSamples, plotSeries } from './chartData.js'

const props = defineProps({
  messages: { type: Array, required: true },
  broker: { type: String, required: true },
  topic: { type: String, required: true },
})

const maxCharts = 8
const maxSeries = 6
const seriesColors = ['green', 'blue', 'orange', 'purple', 'pink', 'teal']
const storageKey = 'columbus-charts:' + JSON.stringify([props.broker, props.topic])
const charts = ref([])
try {
  const saved = JSON.parse(localStorage.getItem(storageKey))
  if (Array.isArray(saved)) charts.value = saved
} catch { /* Charts work with storage disabled. */ }
watch(charts, (value) => {
  try { localStorage.setItem(storageKey, JSON.stringify(value)) } catch { /* Keep the current charts. */ }
})

const dialog = ref(null)
const draft = ref([])
const editing = ref(-1)
const search = ref('')
const samples = computed(() => numericSamples(props.messages))
const fields = computed(() => [...new Set([
  ...samples.value.flatMap(sample => [...sample.fields.keys()]),
  ...draft.value,
])].map(path => ({ path, label: fieldLabel(path) })).sort((a, b) => a.label.localeCompare(b.label)))
const filtered = computed(() => fields.value.filter(field => field.label.toLowerCase().includes(search.value.trim().toLowerCase())))
const plots = computed(() => charts.value.map(paths => plotSeries(samples.value, paths)))
const numbers = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 5 })
const times = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit', second: '2-digit' })

function edit(index = -1) {
  editing.value = index
  draft.value = [...(charts.value[index] ?? [])]
  search.value = ''
  dialog.value.showModal()
}

function save() {
  const next = [...charts.value]
  if (editing.value === -1) next.push([...draft.value])
  else next[editing.value] = [...draft.value]
  charts.value = next
  dialog.value.close()
}

function remove(index) {
  charts.value = charts.value.filter((_, position) => position !== index)
}
</script>

<template>
  <section class="payload-charts" aria-label="Payload charts">
    <div class="chart-toolbar">
      <h4><ChartNoAxesCombined :size="17" /> Charts</h4>
      <button type="button" class="button secondary" :disabled="charts.length >= maxCharts || !fields.length"
        title="Chart numeric JSON fields" @click="edit()"><Plus :size="16" /> Add chart</button>
    </div>
    <p v-if="!charts.length && !fields.length" class="chart-empty">Charts need a numeric field in the recent JSON messages.</p>
    <article v-for="(paths, index) in charts" :key="index" class="chart-card">
      <div class="chart-card-heading">
        <h5>Chart {{ index + 1 }}</h5>
        <div class="inspect-actions">
          <button type="button" class="icon-button" :aria-label="`Edit chart ${index + 1}`" @click="edit(index)"><Pencil :size="15" /></button>
          <button type="button" class="icon-button" :aria-label="`Remove chart ${index + 1}`" @click="remove(index)"><Trash2 :size="15" /></button>
        </div>
      </div>
      <svg v-if="plots[index]" class="chart-plot" viewBox="0 0 640 215" role="img" :aria-label="`Chart ${index + 1}: numeric values by message arrival time`">
        <g v-for="tick in plots[index].ticks" :key="tick.y">
          <line class="chart-gridline" :x1="frame.left" :x2="frame.right" :y1="tick.y" :y2="tick.y" />
          <text :x="frame.left - 7" :y="tick.y + 4" text-anchor="end">{{ numbers.format(tick.value) }}</text>
        </g>
        <line class="chart-gridline" :x1="frame.left" :x2="frame.right" :y1="frame.bottom" :y2="frame.bottom" />
        <text :x="frame.left" y="204">{{ times.format(plots[index].timeStart) }}</text>
        <text v-if="plots[index].timeStart !== plots[index].timeEnd" :x="frame.right" y="204" text-anchor="end">{{ times.format(plots[index].timeEnd) }}</text>
        <g v-for="(series, position) in plots[index].series" :key="series.path" :class="`chart-${seriesColors[position]}`">
          <path :d="series.line" fill="none" stroke="currentColor" stroke-width="2" vector-effect="non-scaling-stroke" />
          <circle v-for="(point, i) in series.points" :key="i" :cx="point.x" :cy="point.y" r="3" fill="currentColor">
            <title>{{ fieldLabel(series.path) }} · {{ numbers.format(point.value) }} · {{ times.format(point.time) }}</title>
          </circle>
        </g>
      </svg>
      <p v-else class="chart-empty">Waiting for numeric values from the selected fields.</p>
      <ul class="chart-legend">
        <li v-for="(path, position) in paths" :key="path" :class="`chart-${seriesColors[position]}`">
          <i></i><span>{{ fieldLabel(path) }}</span>
          <strong v-if="plots[index]?.series[position].latest !== undefined">{{ numbers.format(plots[index].series[position].latest) }}</strong>
        </li>
      </ul>
    </article>

    <dialog ref="dialog" class="settings-dialog" aria-label="Chart series">
      <form @submit.prevent="save">
        <div class="dialog-heading">
          <h2>{{ editing === -1 ? 'Add chart' : 'Edit chart' }}</h2>
        </div>
        <div class="dialog-fields">
          <label>Filter numeric fields<input v-model="search" type="search" autofocus></label>
          <fieldset class="chart-fields">
            <legend>Series ({{ draft.length }}/{{ maxSeries }})</legend>
            <label v-for="field in filtered" :key="field.path" class="check">
              <input v-model="draft" type="checkbox" :value="field.path" :disabled="draft.length === maxSeries && !draft.includes(field.path)">
              <span>{{ field.label }}</span>
            </label>
            <p v-if="!filtered.length" class="chart-empty">No matching numeric fields.</p>
          </fieldset>
        </div>
        <div class="dialog-footer">
          <button type="button" class="button secondary" @click="dialog.close()">Cancel</button>
          <button class="button primary" :disabled="!draft.length">Save chart</button>
        </div>
      </form>
    </dialog>
  </section>
</template>
