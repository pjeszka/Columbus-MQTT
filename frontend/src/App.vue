<script setup>
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import {
  ChartNoAxesCombined, ChevronDown, CircleAlert, Code2, Copy, FolderTree,
  Moon, Network, Plus, Power, Radio, Search, Send, Server, Settings2, Sun, X,
} from '@lucide/vue'
import TopicNode from './TopicNode.vue'
import PanelDivider from './PanelDivider.vue'
import PayloadCharts from './PayloadCharts.vue'
import { formatJson, formatLargeJson, highlightJsonPage, jsonTokens } from './jsonPayload.js'

const brokers = ref([])
const initialized = ref(false)
const apiError = ref('')
const activeId = ref('')
const topicPath = ref('')
const filterText = ref('')
const expanded = ref(new Set())
const history = ref([])
const picked = ref(null)
const retainedMessage = computed(() => history.value.find(message => message.retain))
const historyRows = computed(() => retainedMessage.value
  ? [retainedMessage.value, ...history.value.filter(message => message.id !== retainedMessage.value.id)]
  : history.value)
const raw = ref(false)
const copyStatus = ref('')
const composerTopic = ref('')
const payload = ref('')
const qos = ref(0)
const retain = ref(false)
const publishNotice = ref('')
const publishError = ref(false)
const sending = ref(false)
const busy = ref(false)
const editError = ref('')
const editing = ref('')
const confirmDelete = ref(false)
const profile = ref(null)
const formDialog = ref(null)
const brokersDialog = ref(null)
const publishOpen = ref(false)
const publishInput = ref(null)
const chartsPanel = ref(null)
const chartsVisible = ref(false)
const recentTopics = ref(new Map())
const sidebarSize = panelSize('sidebar', 20, 17, 40)
const historySize = panelSize('history', 30, 20, 70)
const publishSize = panelSize('publish', 32, 19, 42)
const chartsSize = panelSize('charts', 38, 20, 50)

function panelSize(name, initial, min, max) {
  const key = `columbus-panel-${name}`
  const size = ref(initial)
  try {
    const saved = Number(localStorage.getItem(key))
    if (Number.isInteger(saved) && saved >= min && saved <= max) size.value = saved
  } catch { /* Panel resizing works when storage is unavailable. */ }
  watch(size, (value) => {
    try { localStorage.setItem(key, value) } catch { /* Keep the current size. */ }
  })
  return size
}
const colorPreference = window.matchMedia('(prefers-color-scheme: dark)')
const mobileLayout = window.matchMedia('(max-width: 740px)')
const theme = ref('system')
const darkTheme = ref(false)
try {
  const saved = localStorage.getItem('columbus-theme')
  if (saved === 'dark' || saved === 'light') theme.value = saved
} catch { /* The system setting works when storage is unavailable. */ }

function applyTheme() {
  darkTheme.value = theme.value === 'dark' || (theme.value === 'system' && colorPreference.matches)
  document.documentElement.dataset.theme = darkTheme.value ? 'dark' : 'light'
  document.querySelector('meta[name="theme-color"]').content = darkTheme.value ? '#14211c' : '#fbfdfb'
}

applyTheme()
watch(theme, (value) => {
  applyTheme()
  try {
    localStorage.setItem('columbus-theme', value)
  } catch { /* The current theme still applies. */ }
})
onMounted(() => colorPreference.addEventListener('change', applyTheme))
onUnmounted(() => colorPreference.removeEventListener('change', applyTheme))

const browseOpen = ref(false)
const mobilePanel = ref('payload')
const topicHeading = ref(null)
const payloadHeading = ref(null)

function toggleBrowse() {
  browseOpen.value = !browseOpen.value
  if (browseOpen.value) window.scrollTo({ top: 0 })
}

async function chooseTopic(path) {
  selectTopic(path)
  if (mobileLayout.matches) {
    browseOpen.value = false
    mobilePanel.value = 'payload'
    await nextTick()
    topicHeading.value?.focus({ preventScroll: true })
    window.scrollTo({ top: 0 })
  }
}

async function inspectMessage(id) {
  picked.value = picked.value === id ? null : id
  mobilePanel.value = 'payload'
  if (mobileLayout.matches) {
    await nextTick()
    payloadHeading.value?.focus({ preventScroll: true })
  }
}

let timer
let snapshotRequest = 0
let historyRequest = 0

const active = computed(() => brokers.value.find(broker => broker.id === activeId.value))
const currentMessage = computed(() => history.value.find(message => message.id === picked.value) ?? history.value[0])
const query = computed(() => filterText.value.trim().toLowerCase())

const tree = computed(() => {
  const root = { children: [] }
  const recent = recentTopics.value.get(activeId.value)
  for (const topic of active.value?.topics ?? []) {
    if (query.value && !topic.path.toLowerCase().includes(query.value)) continue
    const parts = topic.path.split('/')
    let parent = root
    for (let index = 0; index < parts.length; index += 1) {
      const label = parts[index]
      const path = parts.slice(0, index + 1).join('/')
      let child = parent.children.find(node => node.label === label)
      if (!child) {
        child = { label, path, children: [] }
        parent.children.push(child)
      }
      if (recent?.has(topic.path)) child.branchRecent = true
      if (index === parts.length - 1) {
        child.topic = topic
        child.recent = recent?.has(topic.path)
      }
      parent = child
    }
  }
  return root.children
})

const fullPayload = ref(null)
const payloadPage = ref(0)
const payloadScroll = ref(null)
watch(payloadPage, () => { if (payloadScroll.value) payloadScroll.value.scrollTop = 0 })
const payloadLoading = ref(false)
const payloadError = ref('')
const payloadPageSize = 24 * 1024
let payloadRequest
const payloadUrl = computed(() => currentMessage.value
  ? `/api/brokers/${activeId.value}/messages/${currentMessage.value.id}/payload`
  : '')
watch([payloadUrl, () => currentMessage.value?.received_at], () => {
  payloadRequest?.abort()
  payloadRequest = null
  payloadLoading.value = false
  payloadError.value = ''
  fullPayload.value = null
  payloadPage.value = 0
  if (currentMessage.value?.truncated && currentMessage.value.encoding === 'utf8') {
    loadFullPayload()
  }
})
watch(raw, () => { payloadPage.value = 0 })

async function loadFullPayload() {
  const controller = new AbortController()
  payloadRequest = controller
  payloadLoading.value = true
  payloadError.value = ''
  try {
    const response = await fetch(payloadUrl.value, {
      signal: AbortSignal.any([controller.signal, AbortSignal.timeout(15000)]),
    })
    if (!response.ok) throw new Error(response.status === 410 ? 'The full payload has expired from memory.' : 'Could not load the full payload.')
    const text = await response.text()
    if (!controller.signal.aborted) fullPayload.value = text
  } catch (error) {
    if (!controller.signal.aborted) payloadError.value = error.message
  } finally {
    if (payloadRequest === controller) {
      payloadRequest = null
      payloadLoading.value = false
    }
  }
}

const fullFormatted = computed(() => {
  const text = fullPayload.value
  if (text === null) return null
  try {
    JSON.parse(text)
  } catch {
    return { text, label: 'Text' }
  }
  const formattable = text.length <= 512 * 1024
  return { text: formattable ? formatLargeJson(text) : text, label: 'JSON', formattable }
})

const format = computed(() => {
  if (fullFormatted.value) {
    return raw.value ? { ...fullFormatted.value, text: fullPayload.value } : fullFormatted.value
  }
  const message = currentMessage.value
  if (!message) return { text: '', label: '' }
  if (message.encoding === 'base64') return { text: message.payload, label: 'Base64' }
  if (!message.truncated && /^\s*[\[{"0-9tfn-]/.test(message.payload)) {
    try {
      JSON.parse(message.payload)
      if (raw.value) return { text: message.payload, label: 'JSON' }
      const tokens = formatJson(jsonTokens(message.payload))
      return { text: tokens.map(token => token.value).join(''), label: 'JSON' }
    } catch { /* Plain-text payload. */ }
  }
  return { text: message.payload, label: 'Text' }
})

const payloadPages = computed(() => Math.max(1, Math.ceil(format.value.text.length / payloadPageSize)))
const renderedPayload = computed(() => {
  const { text, label } = format.value
  const start = payloadPage.value * payloadPageSize
  const end = start + payloadPageSize
  const splitsPair = position => /[\uDC00-\uDFFF]/.test(text[position] ?? '')
  const from = start + Number(splitsPair(start))
  const to = end + Number(splitsPair(end))
  if (label === 'JSON' && (!raw.value || fullPayload.value !== null)) return highlightJsonPage(text, from, to)
  return [{ value: text.slice(from, to), type: 'text' }]
})

const phaseLabel = {
  connected: 'Connected',
  connecting: 'Connecting',
  disconnected: 'Disconnected',
  retrying: 'Retrying',
  rejected: 'Subscription rejected',
}

function address(broker) {
  const host = broker.host.includes(':') ? `[${broker.host}]` : broker.host
  return `${host}:${broker.port}`
}

function timestamp(value) {
  if (!value) return '—'
  const date = new Date(value)
  return `${date.toLocaleTimeString('en-GB')}.${String(date.getMilliseconds()).padStart(3, '0')}`
}

function summary(message) {
  if (message.encoding === 'base64') return 'Binary payload'
  if (!message.payload) return 'Empty payload'
  return message.payload.replace(/\s+/g, ' ')
}

async function request(path, method = 'GET', body) {
  const response = await fetch(`/api${path}`, {
    method,
    headers: method === 'GET' ? {} : {
      'X-Columbus-Request': 'workspace',
      'Content-Type': 'application/json',
    },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(6000),
  })
  if (!response.ok) {
    const data = await response.json().catch(() => null)
    throw new Error(data?.error ?? `Request failed (${response.status})`)
  }
  if (response.status === 204 || response.status === 202) return null
  return response.json()
}

async function refreshSnapshot() {
  const sequence = ++snapshotRequest
  try {
    const snapshot = await request('/brokers')
    if (sequence !== snapshotRequest) return
    trackRecentTopics(snapshot.brokers)
    brokers.value = snapshot.brokers
    initialized.value = true
    apiError.value = ''
    if (!active.value) {
      selectBroker(brokers.value.find(broker => broker.status.phase === 'connected')?.id ?? brokers.value[0]?.id ?? '')
    }
    if (!topicPath.value && active.value?.topics.length) {
      const demoTopic = active.value.name === 'Local Mosquitto'
        ? active.value.topics.find(topic => topic.path === 'campus/greenhouse/temperature')
        : null
      selectTopic(demoTopic?.path ?? active.value.topics[0].path)
    }
  } catch (error) {
    if (sequence === snapshotRequest) apiError.value = error.message
  }
}

function trackRecentTopics(nextBrokers) {
  const now = Date.now()
  const previous = new Map(brokers.value.map(broker => [broker.id, broker.topics]))
  const recent = new Map()
  for (const broker of nextBrokers) {
    const before = previous.get(broker.id)
    if (!before) continue
    const counts = new Map(before.map(topic => [topic.path, topic.count]))
    const arrivals = new Map()
    for (const topic of broker.topics) {
      const priorExpiry = recentTopics.value.get(broker.id)?.get(topic.path)
      if (topic.count !== counts.get(topic.path)) arrivals.set(topic.path, now + 2400)
      else if (priorExpiry > now) arrivals.set(topic.path, priorExpiry)
    }
    recent.set(broker.id, arrivals)
  }
  recentTopics.value = recent
}

function fetchTopicHistory(id, topic) {
  return request(`/brokers/${id}/history?topic=${encodeURIComponent(topic)}`)
}

async function refreshHistory() {
  const id = activeId.value
  const topic = topicPath.value
  const sequence = ++historyRequest
  if (!id || !topic) return
  try {
    const result = await fetchTopicHistory(id, topic)
    if (sequence === historyRequest) history.value = result
  } catch (error) {
    if (sequence === historyRequest && !apiError.value) apiError.value = error.message
  }
}

async function poll() {
  await refreshSnapshot()
  await Promise.all([refreshHistory(), chartsPanel.value?.refresh()])
}

onMounted(async () => {
  await poll()
  if (timer !== null) timer = window.setTimeout(tick, 1000)
})
onUnmounted(() => {
  window.clearTimeout(timer)
  timer = null
})

async function tick() {
  await poll()
  if (timer !== null) timer = window.setTimeout(tick, 1000)
}

function selectBroker(id) {
  if (id === activeId.value) return
  activeId.value = id
  filterText.value = ''
  expanded.value = new Set()
  selectTopic('')
  const broker = brokers.value.find(item => item.id === id)
  const demo = broker?.name === 'Local Mosquitto'
    ? broker.topics.find(topic => topic.path === 'campus/greenhouse/temperature')
    : null
  if (broker?.topics.length) selectTopic(demo?.path ?? broker.topics[0].path)
}

function selectTopic(path) {
  topicPath.value = path
}

watch([activeId, topicPath], () => {
  history.value = []
  picked.value = null
  copyStatus.value = ''
  raw.value = false
  refreshHistory()
})

function toggle(path) {
  if (expanded.value.has(path)) expanded.value.delete(path)
  else expanded.value.add(path)
}

async function openSettings(broker = null) {
  editing.value = broker?.id ?? ''
  editError.value = ''
  confirmDelete.value = false
  profile.value = {
    name: broker?.name ?? '',
    host: broker?.host ?? '',
    port: broker?.port ?? 1883,
    filter: broker?.filter ?? '#',
    tls: broker?.tls ?? false,
    username: broker?.username ?? '',
    password: '',
    hasPassword: broker?.has_password ?? false,
    clearPassword: false,
  }
  await nextTick()
  formDialog.value.showModal()
}

function updatePort() {
  if ([1883, 8883].includes(profile.value.port)) {
    profile.value.port = profile.value.tls ? 8883 : 1883
  }
}

async function saveProfile() {
  const { hasPassword, clearPassword, ...data } = profile.value
  data.password = clearPassword ? '' : (data.password || null)
  busy.value = true
  editError.value = ''
  try {
    const result = editing.value
      ? await request(`/brokers/${editing.value}`, 'PUT', data)
      : await request('/brokers', 'POST', data)
    formDialog.value.close()
    if (!result && activeId.value === editing.value) {
      const current = active.value
      const connectionChanged = current && (
        current.host !== data.host.trim() || current.port !== data.port || current.tls !== data.tls
        || current.filter !== data.filter.trim() || (current.username ?? '') !== data.username
        || data.password || clearPassword
      )
      if (connectionChanged) {
        selectTopic('')
      }
    }
    await refreshSnapshot()
    selectBroker(result?.id ?? editing.value)
  } catch (error) {
    editError.value = error.message
  } finally {
    busy.value = false
  }
}

async function deleteProfile() {
  if (!confirmDelete.value) {
    confirmDelete.value = true
    return
  }
  busy.value = true
  editError.value = ''
  try {
    await request(`/brokers/${editing.value}`, 'DELETE')
    formDialog.value.close()
    await poll()
  } catch (error) {
    editError.value = error.message
  } finally {
    busy.value = false
  }
}

async function toggleConnection() {
  if (!active.value) return
  const { id, enabled } = active.value
  busy.value = true
  actionError.value = ''
  try {
    await request(`/brokers/${id}/enabled`, 'POST', { enabled: !enabled })
    await refreshSnapshot()
  } catch (error) {
    actionError.value = error.message
  } finally {
    busy.value = false
  }
}

const actionError = ref('')
watch(activeId, () => {
  actionError.value = ''
  publishOpen.value = false
  chartsVisible.value = false
}, { flush: 'sync' })

async function togglePublish() {
  publishOpen.value = !publishOpen.value
  if (!publishOpen.value) return
  composerTopic.value = topicPath.value
  publishNotice.value = ''
  await nextTick()
  publishInput.value?.closest('.publish-pane')?.scrollIntoView({ block: 'nearest' })
  publishInput.value?.focus({ preventScroll: true })
}

async function publish() {
  const id = activeId.value
  const topic = composerTopic.value
  sending.value = true
  publishNotice.value = ''
  publishError.value = false
  try {
    await request(`/brokers/${id}/publish`, 'POST', { topic, payload: payload.value, qos: qos.value, retain: retain.value })
    if (id === activeId.value) publishNotice.value = `Queued for ${topic}`
    await poll()
  } catch (error) {
    if (id === activeId.value) {
      publishError.value = true
      publishNotice.value = error.message
    }
  } finally {
    sending.value = false
  }
}

async function copyPayload() {
  try {
    if (navigator.clipboard) {
      await navigator.clipboard.writeText(format.value.text)
    } else {
      if (payloadPages.value > 1) {
        const field = document.createElement('textarea')
        field.value = format.value.text
        field.style.cssText = 'position:fixed;opacity:0'
        document.body.append(field)
        try {
          field.select()
          if (!document.execCommand('copy')) throw new Error('Copy unavailable')
        } finally { field.remove() }
        copyStatus.value = 'Copied'
        return
      }
      const selection = window.getSelection()
      const range = document.createRange()
      range.selectNodeContents(document.querySelector('.payload-code'))
      selection.removeAllRanges()
      selection.addRange(range)
      if (!document.execCommand('copy')) throw new Error('Copy unavailable')
      selection.removeAllRanges()
    }
    copyStatus.value = 'Copied'
  } catch {
    copyStatus.value = 'Select text to copy'
  }
}

watch(() => currentMessage.value?.id, () => { copyStatus.value = '' })
</script>

<template>
  <header class="topbar">
    <div class="brand">
      <div class="brand-mark"><Network :size="22" :stroke-width="2.1" /></div>
      <h1>Columbus <span>MQTT</span></h1>
    </div>
    <div class="header-broker">
      <button type="button" class="button secondary broker-picker" aria-haspopup="dialog" @click="brokersDialog.showModal()">
        <Server :size="17" />
        <span class="broker-picker-text">
          <strong>{{ active?.name ?? 'Brokers' }}</strong>
          <small v-if="active"><i class="broker-dot" :class="active.status.phase"></i>{{ phaseLabel[active.status.phase] }}</small>
        </span>
        <ChevronDown :size="15" />
      </button>
      <button v-if="active" type="button" class="button secondary connection-toggle" :disabled="busy"
        :aria-label="active.enabled ? 'Disconnect broker' : 'Connect broker'"
        :title="active.enabled ? 'Disconnect broker' : 'Connect broker'" @click="toggleConnection"><Power :size="17" /></button>
    </div>
    <div class="top-actions">
      <template v-if="active">
        <button type="button" class="button secondary header-tool" aria-label="Add chart" title="Add chart" aria-haspopup="dialog"
          :disabled="!chartsPanel?.canAdd" @click="chartsPanel?.edit()">
          <ChartNoAxesCombined :size="17" /><span>Add chart</span>
        </button>
        <button type="button" class="button secondary header-tool" aria-label="Publish" title="Publish"
          :disabled="(!publishOpen && active.status.phase !== 'connected') || sending"
          :aria-expanded="publishOpen" :aria-controls="publishOpen ? 'publish-pane' : undefined" @click="togglePublish">
          <Send :size="16" /><span>Publish</span>
        </button>
      </template>
      <label class="theme-switch" title="Dark mode">
        <input type="checkbox" role="switch" aria-label="Dark mode" :checked="darkTheme"
          @change="theme = $event.target.checked ? 'dark' : 'light'">
        <span class="theme-track" aria-hidden="true"><Sun :size="12" /><Moon :size="12" /></span>
      </label>
      <button type="button" class="button secondary browse-toggle" aria-label="Browse topics" aria-controls="broker-navigation"
        :aria-expanded="browseOpen" @click="toggleBrowse"><FolderTree :size="17" /> <span>Topics</span></button>
    </div>
  </header>

  <div class="workspace" :style="{ '--sidebar-size': `${sidebarSize}%` }">
    <aside id="broker-navigation" class="sidebar" :class="{ 'browse-open': browseOpen }" aria-label="Topics">
      <section class="topics-section">
        <div class="side-heading"><FolderTree :size="17" /><h2>Topic tree</h2><span class="side-count">{{ active?.topics.length ?? 0 }}</span></div>
        <label class="search"><Search :size="16" /><input v-model="filterText" type="search" placeholder="Filter topics…" aria-label="Filter topics"></label>
        <div v-if="!tree.length" class="side-empty">{{ query ? 'No topics match your filter.' : 'Topics appear as messages arrive.' }}</div>
        <ul v-else class="tree">
          <TopicNode v-for="node in tree" :key="node.path" :node="node" :selected="topicPath"
            :expanded="expanded" :filtering="Boolean(query)" @select="chooseTopic" @toggle="toggle" />
        </ul>
      </section>
    </aside>

    <PanelDivider v-model="sidebarSize" label="Resize topic panel" controls="broker-navigation" :min="17" :max="40" />

    <main class="content">
      <div v-if="apiError" class="banner error" role="alert"><CircleAlert :size="17" /> {{ apiError }}. Reconnecting to the workspace…</div>
      <template v-if="active">
        <div v-if="actionError || active.status.detail" class="banner" :class="{ error: actionError || active.status.phase === 'rejected' }" role="status">
          <CircleAlert :size="16" /> {{ actionError || active.status.detail }}
        </div>

        <div class="workspace-panes" :style="{ '--publish-size': `${publishSize}%`, '--charts-size': `${chartsSize}%` }">
          <section v-if="publishOpen" id="publish-pane" class="publish-pane" aria-labelledby="publish-title">
            <form @submit.prevent="publish">
              <div class="pane-toolbar">
                <h3 id="publish-title">Publish message</h3>
                <span v-if="publishNotice" role="status" :class="{ 'error-text': publishError }">{{ publishNotice }}</span>
                <button class="button primary" :disabled="sending || active.status.phase !== 'connected'"><Send :size="15" /> {{ sending ? 'Sending…' : 'Send' }}</button>
                <button type="button" class="icon-button" aria-label="Close publish pane" :disabled="sending" @click="togglePublish"><X :size="17" /></button>
              </div>
              <div class="form-fields publish-inputs">
                <label>Topic<input v-model="composerTopic" required placeholder="e.g. campus/greenhouse/setpoint" maxlength="512"></label>
                <label>QoS<select v-model="qos"><option :value="0">0 · At most once</option><option :value="1">1 · At least once</option><option :value="2">2 · Exactly once</option></select></label>
                <label class="check switch"><input v-model="retain" type="checkbox" role="switch"> Retain</label>
                <label class="publish-payload">Payload<textarea ref="publishInput" v-model="payload" rows="3" placeholder="Enter text or JSON"></textarea></label>
              </div>
            </form>
          </section>
          <PanelDivider v-if="publishOpen" v-model="publishSize" label="Resize publish panel" controls="publish-pane" :min="19" :max="42" horizontal />

          <section class="message-card" aria-labelledby="topic-heading">
            <header class="pane-toolbar message-toolbar">
              <h2 id="topic-heading" ref="topicHeading" tabindex="-1" :title="topicPath">{{ topicPath || 'Topics' }}</h2>
            </header>
          <div v-if="history.length" class="message-switch" role="group" aria-label="Message view">
            <button type="button" :aria-pressed="mobilePanel === 'payload'" @click="mobilePanel = 'payload'">Payload</button>
            <button type="button" :aria-pressed="mobilePanel === 'history'" @click="mobilePanel = 'history'">History</button>
          </div>
          <div v-if="history.length" class="message-grid" :data-panel="mobilePanel" :style="{ '--history-size': `${historySize}%` }">
            <div id="message-history" class="history-list" aria-label="Recent messages">
              <div class="history-heading"><span>Received</span><span>Payload</span><span>QoS</span></div>
              <button v-for="message in historyRows" :key="message.id" type="button" class="message-row"
                :aria-pressed="currentMessage?.id === message.id"
                @click="inspectMessage(message.id)">
                <time :datetime="message.received_at" :title="new Date(message.received_at).toLocaleString()">{{ timestamp(message.received_at) }}</time>
                <span><strong v-if="message.retain" class="retained-label">Retained · </strong>{{ summary(message) }}</span>
                <small>{{ message.qos }}</small>
              </button>
            </div>
            <PanelDivider v-model="historySize" label="Resize history and payload panels" controls="message-history" :min="20" :max="70" />
            <div class="inspector">
              <div class="inspector-heading">
                <div class="heading-label"><Code2 :size="16" /><h4 ref="payloadHeading" tabindex="-1">Payload</h4><span class="format-tag">{{ format.label }}</span></div>
                <div class="payload-stats"><span>{{ currentMessage.bytes.toLocaleString() }} B</span><span>QoS {{ currentMessage.qos }}</span></div>
                <div class="inspect-actions">
                  <button v-if="format.label === 'JSON' && format.formattable !== false" type="button" class="text-button" @click="raw = !raw">{{ raw ? 'Format' : 'Raw' }}</button>
                  <button v-if="payloadError && currentMessage.encoding === 'utf8'" type="button"
                    class="text-button" @click="loadFullPayload">Retry full payload</button>
                  <a v-if="currentMessage.truncated" class="text-button" :href="payloadUrl" download>Download</a>
                  <button type="button" class="icon-button" aria-label="Copy payload" @click="copyPayload"><Copy :size="15" /></button>
                </div>
              </div>
              <div ref="payloadScroll" class="inspector-content">
                <pre :key="payloadPage" class="payload-code" tabindex="0" aria-label="Message payload"><code><span v-for="(token, index) in renderedPayload" :key="index" :class="`json-${token.type}`">{{ token.value }}</span></code><template v-if="!format.text">Empty payload</template></pre>
              </div>
              <div v-if="currentMessage.retain || (currentMessage.truncated && fullPayload === null) || payloadPages > 1 || payloadError || copyStatus || picked !== null" class="message-meta">
                <span v-if="currentMessage.retain">Retained</span><span v-if="payloadLoading" role="status">Loading full payload…</span>
                <span v-else-if="currentMessage.truncated && fullPayload === null && !payloadError">Binary preview</span>
                <span v-if="payloadError" role="alert">{{ payloadError }}</span>
                <template v-if="payloadPages > 1">
                  <button type="button" class="text-button" :disabled="payloadPage === 0" @click="payloadPage--">Previous</button>
                  <span>Page {{ payloadPage + 1 }} / {{ payloadPages }}</span>
                  <button type="button" class="text-button" :disabled="payloadPage + 1 >= payloadPages" @click="payloadPage++">Next</button>
                </template>
                <span v-if="copyStatus" role="status">{{ copyStatus }}</span>
                <button v-if="picked !== null" type="button" class="text-button follow" @click="picked = null">Follow latest</button>
              </div>
            </div>
          </div>
          <div v-else class="empty-state"><Radio :size="24" /><strong>{{ topicPath ? 'No recent messages' : 'Choose a topic' }}</strong><span>{{ topicPath ? 'Incoming messages for this topic will appear here.' : 'Browse topics to inspect their messages.' }}</span></div>
          </section>
          <PanelDivider v-if="chartsVisible" v-model="chartsSize" label="Resize charts panel" controls="charts-pane" :min="20" :max="50" horizontal reverse />
          <PayloadCharts :key="activeId" ref="chartsPanel" :messages="history" :broker="activeId" :topic="topicPath"
            :topics="active.topics" :load-history="fetchTopicHistory" @visibility="chartsVisible = $event" />
        </div>

      </template>

      <section v-else class="card empty-state welcome">
        <div class="topic-icon"><Network :size="26" /></div>
        <h2>{{ initialized ? 'Connect to an MQTT broker' : 'Loading workspace' }}</h2>
        <p v-if="initialized">Add a connection to browse topics, inspect messages, and publish.</p>
        <button v-if="initialized" type="button" class="button primary" @click="openSettings()"><Plus :size="17" /> Add broker</button>
      </section>
    </main>
  </div>

  <dialog ref="brokersDialog" class="settings-dialog" aria-labelledby="brokers-title">
    <div class="dialog-heading">
      <h2 id="brokers-title">Brokers</h2>
      <button type="button" class="icon-button" aria-label="Close brokers" @click="brokersDialog.close()"><X :size="20" /></button>
    </div>
    <div class="broker-list">
        <div v-if="!brokers.length" class="side-empty">{{ initialized ? 'Add a broker to get started.' : 'Loading connections…' }}</div>
        <div v-for="broker in brokers" :key="broker.id" class="broker-item" :class="{ 'broker-active': broker.id === activeId }">
          <button type="button" class="broker-select" :aria-pressed="broker.id === activeId" @click="selectBroker(broker.id); brokersDialog.close()">
            <span class="broker-icon"><Server :size="17" /></span>
            <span class="broker-info"><strong>{{ broker.name }}</strong><small>{{ address(broker) }}</small></span>
            <i class="broker-dot" :class="broker.status.phase" :title="phaseLabel[broker.status.phase]"
              :aria-label="phaseLabel[broker.status.phase]" role="img"></i>
          </button>
          <button type="button" class="icon-button broker-settings" :aria-label="`Edit ${broker.name}`" @click="openSettings(broker)"><Settings2 :size="15" /></button>
        </div>
    </div>

    <div class="dialog-footer">
      <button type="button" class="button primary" @click="openSettings()"><Plus :size="17" /> Add broker</button>
    </div>
  </dialog>

  <dialog ref="formDialog" class="settings-dialog" aria-labelledby="broker-form-title" @cancel.prevent="!busy && formDialog.close()">
    <form v-if="profile" @submit.prevent="saveProfile">
      <div class="dialog-heading">
        <h2 id="broker-form-title">{{ editing ? 'Edit broker' : 'Add broker' }}</h2>
        <button type="button" class="icon-button" aria-label="Close broker settings" :disabled="busy" @click="formDialog.close()"><X :size="20" /></button>
      </div>
      <div class="form-fields">
        <label>Name<input v-model="profile.name" required maxlength="80" placeholder="e.g. Local Mosquitto"></label>
        <div class="address-fields">
          <label>Host<input v-model="profile.host" required placeholder="broker.example.com"></label>
          <label>Port<input v-model.number="profile.port" type="number" required min="1" max="65535"></label>
        </div>
        <label class="check switch"><input v-model="profile.tls" type="checkbox" role="switch" @change="updatePort"> TLS</label>
        <label>Topic filter<input v-model="profile.filter" required maxlength="512" placeholder="#"><small>Use # for standard topics or $SYS/# for broker statistics.</small></label>
        <div class="credential-fields">
          <label>Username<input v-model="profile.username" autocomplete="off"></label>
          <label>Password<input v-model="profile.password" type="password" autocomplete="new-password"
            :placeholder="profile.hasPassword ? 'Keep saved password' : 'Optional'" :disabled="profile.clearPassword"></label>
        </div>
        <label v-if="profile.hasPassword" class="check"><input v-model="profile.clearPassword" type="checkbox"> Clear saved password</label>
        <p v-if="editError" class="error-text" role="alert">{{ editError }}</p>
      </div>
      <div class="dialog-footer">
        <button v-if="editing" type="button" class="button danger" :disabled="busy" @click="deleteProfile">{{ confirmDelete ? 'Confirm removal' : 'Remove broker' }}</button>
        <button type="button" class="button secondary" :disabled="busy" @click="formDialog.close()">Cancel</button>
        <button class="button primary" :disabled="busy">{{ editing ? 'Save changes' : 'Save and connect' }}</button>
      </div>
    </form>
  </dialog>
</template>
