<script setup>
import { ChevronRight, Folder, FolderOpen, Radio } from '@lucide/vue'

defineProps({
  node: { type: Object, required: true },
  selected: { type: String, default: '' },
  closed: { type: Set, required: true },
  filtering: Boolean,
})
defineEmits(['select', 'toggle'])
</script>

<template>
  <li>
    <div class="tree-row" :class="{ 'tree-selected': node.topic?.path === selected }">
      <button v-if="node.children.length" type="button" class="tree-toggle"
        :aria-label="`${closed.has(node.path) && !filtering ? 'Expand' : 'Collapse'} ${node.label}`"
        :aria-expanded="filtering || !closed.has(node.path)" @click="$emit('toggle', node.path)">
        <ChevronRight :size="14" :class="{ expanded: filtering || !closed.has(node.path) }" />
      </button>
      <span v-else class="tree-spacer"></span>
      <button type="button" class="tree-label" :title="node.path"
        :aria-current="node.topic?.path === selected ? 'true' : undefined"
        @click="node.topic ? $emit('select', node.topic.path) : $emit('toggle', node.path)">
        <component :is="node.children.length ? (filtering || !closed.has(node.path) ? FolderOpen : Folder) : Radio" :size="15" />
        <span>{{ node.label || '(empty level)' }}</span>
        <small v-if="node.topic">{{ node.topic.count.toLocaleString() }}</small>
      </button>
    </div>
    <ul v-if="node.children.length && (filtering || !closed.has(node.path))" class="tree-children">
      <TopicNode v-for="child in node.children" :key="child.path" :node="child"
        :selected="selected" :closed="closed" :filtering="filtering"
        @select="$emit('select', $event)" @toggle="$emit('toggle', $event)" />
    </ul>
  </li>
</template>
