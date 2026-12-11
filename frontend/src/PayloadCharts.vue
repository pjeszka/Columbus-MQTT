<script setup>
import { computed, onMounted, ref, shallowReactive, watch } from 'vue'
import { CalendarRange, Pencil, RotateCcw, Trash2 } from '@lucide/vue'
import { fieldLabel, numericSample } from './chartData.js'
import ChartPlot from './ChartPlot.vue'

const props = defineProps({
  broker: { type: String, required: true },
  topic: { type: String, required: true },
  topics: { type: Array, required: true },
  loadHistory: { type: Function, required: true },
})
const emit = defineEmits(['visibility'])

const maxCharts = 8
const maxSeries = 6
const seriesColors = ['green', 'blue', 'orange', 'purple', 'pink', 'teal']
const storageKey = 'columbus-broker-charts:' + props.broker
const charts = ref(loadCharts())
const dialog = ref(null)
const draft = ref([])
const editing = ref(-1)
const editTopic = ref('')
const search = ref('')
const cache = shallowReactive(new Map())
const fetching = new Set()

function loadCharts() {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey))
    if (Array.isArray(saved)) return saved
    const legacy = []
    const prefix = 'columbus-charts:'
    for (const key of Object.keys(localStorage)) {
      if (!key.startsWith(prefix)) continue
      const [broker, topic] = JSON.parse(key.slice(prefix.length))
      if (broker !== props.broker) continue
      for (const paths of JSON.parse(localStorage.getItem(key)) ?? []) {
        legacy.push(paths.map(path => JSON.stringify([topic, path])))
      }
    }
    return legacy
  } catch { return [] }
}

function source(value) {
  const [topic, path] = JSON.parse(value)
  return { topic, path }
}

function seriesLabel(value) {
  const { topic, path } = source(value)
  return `${topic} · ${fieldLabel(path)}`
}

watch(charts, (value) => {
  emit('visibility', value.length > 0)
  try { localStorage.setItem(storageKey, JSON.stringify(value)) } catch { /* Keep the current charts. */ }
}, { immediate: true })

const samplesByTopic = computed(() => new Map([...cache].map(([topic, entry]) => [topic, entry.samples])))
const fields = computed(() => {
  const paths = new Set()
  for (const { fields } of cache.get(editTopic.value)?.samples ?? []) {
    for (const path of fields.keys()) paths.add(path)
  }
  return [...paths].map(path => ({
    value: JSON.stringify([editTopic.value, path]),
    label: fieldLabel(path),
  })).sort((a, b) => a.label.localeCompare(b.label))
})
const filtered = computed(() => fields.value.filter(field => field.label.toLowerCase().includes(search.value.trim().toLowerCase())))
async function refresh() {
  const needed = new Set(charts.value.flat().map(value => source(value).topic))
  if (dialog.value?.open && editTopic.value) needed.add(editTopic.value)
  for (const topic of cache.keys()) {
    if (!needed.has(topic)) cache.delete(topic)
  }
  await Promise.all(props.topics.map(async ({ path, count, latest_at }) => {
    if (!needed.has(path) || fetching.has(path)) return
    const revision = `${count}:${latest_at}`
    const previous = cache.get(path)
    if (previous?.revision === revision) return
    fetching.add(path)
    try {
      const { generation, oldest_id, samples } = await props.loadHistory(props.broker, path, previous)
      const firstNewSecond = Math.floor((samples[0]?.time ?? Infinity) / 1000)
      const kept = generation === previous?.generation && oldest_id !== null
        ? previous.samples.filter(sample => sample.id >= oldest_id && Math.floor(sample.time / 1000) < firstNewSecond)
        : []
      const updated = [...kept, ...samples.map(numericSample)]
      cache.set(path, { samples: updated, revision, generation, after: updated.at(-1)?.id ?? 0 })
    } catch { /* Retry on the next workspace refresh. */ }
    finally { fetching.delete(path) }
  }))
}

function edit(index = -1) {
  if (index === -1 && charts.value.length >= maxCharts) return
  editing.value = index
  draft.value = [...(charts.value[index] ?? [])]
  editTopic.value = draft.value.length ? source(draft.value[0]).topic : props.topic || props.topics[0]?.path || ''
  search.value = ''
  dialog.value.showModal()
  refresh()
}

function save() {
  const next = [...charts.value]
  if (editing.value === -1) next.push([...draft.value])
  else next[editing.value] = [...draft.value]
  charts.value = next
  dialog.value.close()
  refresh()
}

function remove(index) {
  charts.value = charts.value.filter((_, position) => position !== index)
  refresh()
}

watch(editTopic, () => {
  search.value = ''
  refresh()
})
onMounted(refresh)
defineExpose({ edit, refresh, canAdd: computed(() => charts.value.length < maxCharts) })
</script>

<template>
  <section v-if="charts.length" id="charts-pane" class="payload-charts" aria-label="Charts">
    <div class="pane-toolbar"><h3>Charts</h3></div>
    <div class="chart-grid" :style="{ '--chart-count': charts.length }">
    <article v-for="(sources, index) in charts" :key="index" class="chart-card">
      <ChartPlot :key="JSON.stringify(sources)" :samples="samplesByTopic" :sources="sources.map(source)"
        :labels="sources.map(seriesLabel)" :colors="seriesColors" :number="index + 1">
        <template #header="{ zoomed, reset, openRange, hasData }">
          <div class="chart-card-heading">
            <h5>Chart {{ index + 1 }}</h5>
            <div class="inspect-actions">
                  <button type="button" class="icon-button" aria-label="Chart time range" title="Chart time range" :disabled="!hasData" @click="openRange"><CalendarRange :size="15" /></button>
              <button type="button" class="icon-button" aria-label="Reset Y-axis zoom" title="Reset Y-axis zoom"
                :disabled="!zoomed" @click="reset"><RotateCcw :size="15" /></button>
              <button type="button" class="icon-button" :aria-label="`Edit chart ${index + 1}`" @click="edit(index)"><Pencil :size="15" /></button>
              <button type="button" class="icon-button" :aria-label="`Remove chart ${index + 1}`" @click="remove(index)"><Trash2 :size="15" /></button>
            </div>
          </div>
        </template>
      </ChartPlot>
    </article>
    </div>
  </section>

    <dialog ref="dialog" class="settings-dialog" aria-label="Chart series">
      <form @submit.prevent="save">
        <div class="dialog-heading">
          <h2>{{ editing === -1 ? 'Add chart' : 'Edit chart' }}</h2>
        </div>
        <div class="form-fields">
          <label>Source topic<select v-model="editTopic">
            <option v-if="!topics.length" disabled value="">No topics available</option>
            <option v-for="item in topics" :key="item.path" :value="item.path">{{ item.path }}</option>
          </select></label>
          <label>Filter numeric fields<input v-model="search" type="search" autofocus></label>
          <fieldset class="chart-fields">
            <legend>Series ({{ draft.length }}/{{ maxSeries }})</legend>
            <label v-for="field in filtered" :key="field.value" class="check">
              <input v-model="draft" type="checkbox" :value="field.value" :disabled="draft.length === maxSeries && !draft.includes(field.value)">
              <span>{{ field.label }}</span>
            </label>
            <p v-if="!filtered.length" class="chart-empty">No matching numeric fields.</p>
          </fieldset>
          <ul v-if="draft.length" class="chart-draft" aria-label="Selected series">
            <li v-for="value in draft" :key="value">
              <span>{{ seriesLabel(value) }}</span>
              <button type="button" class="icon-button" :aria-label="`Remove ${seriesLabel(value)}`" @click="draft = draft.filter(series => series !== value)">×</button>
            </li>
          </ul>
        </div>
        <div class="dialog-footer">
          <button type="button" class="button secondary" @click="dialog.close()">Cancel</button>
          <button class="button primary" :disabled="!draft.length">Save chart</button>
        </div>
      </form>
    </dialog>
</template>
