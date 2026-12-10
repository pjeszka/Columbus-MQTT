<script setup>
const size = defineModel({ type: Number, required: true })
const props = defineProps({
  label: { type: String, required: true },
  controls: { type: String, required: true },
  min: { type: Number, required: true },
  max: { type: Number, required: true },
})

let drag

function begin(event) {
  if (event.button !== 0 || drag) return
  const handle = event.currentTarget
  const width = handle.parentElement.clientWidth - handle.offsetWidth
  if (width <= 0) return
  handle.focus({ preventScroll: true })
  handle.setPointerCapture(event.pointerId)
  drag = { id: event.pointerId, x: event.clientX, width, size: size.value }
}

function resize(value) {
  size.value = Math.max(props.min, Math.min(props.max, Math.round(value)))
}

function move(event) {
  if (drag?.id === event.pointerId) {
    resize(drag.size + 100 * (event.clientX - drag.x) / drag.width)
  }
}

function end(event) {
  if (drag?.id === event.pointerId) drag = null
}

function keyResize(event) {
  const values = {
    ArrowLeft: size.value - 2,
    ArrowRight: size.value + 2,
    Home: props.min,
    End: props.max,
  }
  if (!Object.hasOwn(values, event.key)) return
  event.preventDefault()
  resize(values[event.key])
}
</script>

<template>
  <div class="panel-divider" role="separator" aria-orientation="vertical" tabindex="0"
    :aria-label="label" :aria-controls="controls"
    :aria-valuemin="min" :aria-valuemax="max" :aria-valuenow="size" :aria-valuetext="`${size}%`"
    @pointerdown="begin" @pointermove="move" @lostpointercapture="end" @keydown="keyResize"></div>
</template>
