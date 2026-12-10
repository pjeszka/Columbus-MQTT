<script setup>
const size = defineModel({ type: Number, required: true })
const props = defineProps({
  label: { type: String, required: true },
  controls: { type: String, required: true },
  min: { type: Number, required: true },
  max: { type: Number, required: true },
  horizontal: Boolean,
  reverse: Boolean,
})

let drag

function begin(event) {
  if (event.button !== 0 || drag) return
  const handle = event.currentTarget
  const span = props.horizontal ? handle.parentElement.clientHeight : handle.parentElement.clientWidth
  if (span <= 0) return
  handle.focus({ preventScroll: true })
  handle.setPointerCapture(event.pointerId)
  drag = { id: event.pointerId, start: position(event), span, size: size.value }
}

function resize(value) {
  size.value = Math.max(props.min, Math.min(props.max, Math.round(value)))
}

function position(event) {
  return props.horizontal ? event.clientY : event.clientX
}

function move(event) {
  if (drag?.id === event.pointerId) {
    const direction = props.reverse ? -1 : 1
    resize(drag.size + direction * 100 * (position(event) - drag.start) / drag.span)
  }
}

function end(event) {
  if (drag?.id === event.pointerId) drag = null
}

function keyResize(event) {
  const direction = props.reverse ? -1 : 1
  const values = {
    [props.horizontal ? 'ArrowUp' : 'ArrowLeft']: size.value - direction * 2,
    [props.horizontal ? 'ArrowDown' : 'ArrowRight']: size.value + direction * 2,
    Home: props.min,
    End: props.max,
  }
  if (!Object.hasOwn(values, event.key)) return
  event.preventDefault()
  resize(values[event.key])
}
</script>

<template>
  <div class="panel-divider" role="separator" :aria-orientation="horizontal ? 'horizontal' : 'vertical'" tabindex="0"
    :aria-label="label" :aria-controls="controls"
    :aria-valuemin="min" :aria-valuemax="max" :aria-valuenow="size" :aria-valuetext="`${size}%`"
    @pointerdown="begin" @pointermove="move" @lostpointercapture="end" @keydown="keyResize"></div>
</template>
