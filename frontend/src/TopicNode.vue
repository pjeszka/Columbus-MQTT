<script setup>
import { computed } from 'vue'
import { ChevronRight, Folder, FolderOpen, Radio } from '@lucide/vue'

const props = defineProps({
  node: { type: Object, required: true },
  selected: { type: String, default: '' },
  expanded: { type: Set, required: true },
  filtering: Boolean,
})
defineEmits(['select', 'toggle'])

const collapsed = computed(() => !props.filtering && !props.expanded.has(props.node.path))
const receiving = computed(() => props.node.recent || (collapsed.value && props.node.branchRecent))
</script>

<template>
  <li>
    <div class="tree-row" :class="{ 'tree-selected': node.topic?.path === selected, 'tree-receiving': receiving }">
      <button v-if="node.children.length" type="button" class="tree-toggle"
        :aria-label="`${collapsed ? 'Expand' : 'Collapse'} ${node.label}`"
        :aria-expanded="!collapsed" @click="$emit('toggle', node.path)">
        <ChevronRight :size="14" :class="{ expanded: !collapsed }" />
      </button>
      <span v-else class="tree-spacer"></span>
      <button type="button" class="tree-label" :title="node.path"
        :aria-current="node.topic?.path === selected ? 'true' : undefined"
        @click="node.topic ? $emit('select', node.topic.path) : $emit('toggle', node.path)">
        <component :is="node.children.length ? (!collapsed ? FolderOpen : Folder) : Radio" :size="15" />
        <span>{{ node.label || '(empty level)' }}</span>
        <i v-if="receiving" class="topic-activity" role="img" aria-label="New message" title="New message"></i>
        <small v-if="node.topic">{{ node.topic.count.toLocaleString() }}</small>
      </button>
    </div>
    <ul v-if="node.children.length && (!collapsed)" class="tree-children">
      <TopicNode v-for="child in node.children" :key="child.path" :node="child"
        :selected="selected" :expanded="expanded" :filtering="filtering"
        @select="$emit('select', $event)" @toggle="$emit('toggle', $event)" />
    </ul>
  </li>
</template>
