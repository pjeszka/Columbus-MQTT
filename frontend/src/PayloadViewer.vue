<script setup>
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { highlightJsonRange, indexJsonTokens } from './jsonPayload.js'

const props = defineProps({
  text: { type: String, required: true },
  highlight: Boolean,
})
const viewport = ref(null)
const block = ref(0)
const viewportHeight = ref(400)
const columns = ref(80)
const lineHeight = 23
const padding = 14
const overscan = 20
let observer

const starts = computed(() => {
  const lines = [0]
  const text = props.text
  for (let start = 0; start < text.length;) {
    let end = Math.min(start + columns.value, text.length)
    for (let i = start; i <= end; i++) {
      if (text[i] === '\n') {
        end = i + 1
        break
      }
    }
    if (/[\uDC00-\uDFFF]/.test(text[end] ?? '')) end++
    if (end < text.length) lines.push(end)
    start = end
  }
  return lines
})

const checkpoints = computed(() => props.highlight ? indexJsonTokens(props.text) : [])

// Padding represents the rows outside the viewport so the scrollbar spans the document.
const visible = computed(() => {
  const first = Math.max(0, Math.min(block.value - overscan, starts.value.length - 1))
  const last = Math.min(starts.value.length, first + Math.ceil(viewportHeight.value / lineHeight) + 3 * overscan)
  const from = starts.value[first]
  const to = starts.value[last] ?? props.text.length
  const tokens = props.highlight
    ? highlightJsonRange(props.text, from, to, checkpoints.value)
    : [{ type: 'text', value: props.text.slice(from, to) }]
  const spans = []
  let offset = from
  let row = first + 1
  for (const token of tokens) {
    const end = offset + token.value.length
    let start = 0
    while (row < last && starts.value[row] <= end) {
      const split = starts.value[row] - offset
      if (props.text[starts.value[row] - 1] !== '\n') {
        if (split > start) spans.push({ type: token.type, value: token.value.slice(start, split) })
        spans.push({ type: 'text', value: '\n' })
        start = split
      }
      row++
    }
    if (start < token.value.length) spans.push({ type: token.type, value: token.value.slice(start) })
    offset = end
  }
  return { spans, top: padding + first * lineHeight, bottom: padding + (starts.value.length - last) * lineHeight }
})

function scroll() {
  block.value = Math.max(0, Math.floor((viewport.value.scrollTop - padding) / (lineHeight * overscan)) * overscan)
}

onMounted(() => {
  observer = new ResizeObserver(([entry]) => {
    if (!entry.contentRect.width) return
    viewportHeight.value = entry.contentRect.height
    columns.value = Math.max(20, Math.floor((entry.contentRect.width - 36) / 8.5))
    scroll()
  })
  observer.observe(viewport.value)
})
onUnmounted(() => observer?.disconnect())
watch(() => props.text, () => {
  viewport.value?.scrollTo(0, 0)
  block.value = 0
})
</script>

<template>
  <div ref="viewport" class="inspector-content" tabindex="0" aria-label="Message payload" @scroll.passive="scroll">
    <pre class="payload-code" :style="{ paddingBlock: `${visible.top}px ${visible.bottom}px` }"><code><span v-for="(token, index) in visible.spans" :key="index" :class="`json-${token.type}`">{{ token.value }}</span></code><template v-if="!text">Empty payload</template></pre>
  </div>
</template>
