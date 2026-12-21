<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch, watchPostEffect } from 'vue'
import {
  CassetteTape, CircuitBoard, Circle, Download, Eject, FolderOpen, Gamepad2,
  HardDrive, Play, Printer, Rewind, RotateCcw, Square, X,
} from '@lucide/vue'
import type { Machine } from './generated/recec_wasm'
import GamePort, { type GamePortMode } from './GamePort.vue'
import { drawSheet, printSheets } from './printer'

const props = defineProps<{ vm: Machine, info: Uint32Array, active: boolean, ia: boolean }>()
const iieMemory = ref(false)
function toggleMapping() {
  if (props.vm.set_iie_memory(!iieMemory.value)) iieMemory.value = !iieMemory.value
}
const caps = defineModel<boolean>('caps', { required: true })
const emit = defineEmits<{ refresh: [], reboot: [cold: boolean, test: boolean] }>()
const tabs = [
  ['tape', '磁带', CassetteTape], ['disk', '软驱', HardDrive],
  ['pad', '手柄', Gamepad2], ['expansion', '扩展', Printer], ['board', '主板', CircuitBoard],
] as const
const panel = ref('')
const message = ref('')
const loading = ref(false)
const tapeName = ref('')
const applesoft = ref(false)
const recorded = ref(false)
const drives = ref(Array.from({ length: props.vm.drive_count }, () => ({ name: '', protect: true })))
const padMode = ref<GamePortMode>('off')
const manualAxes = ref([128, 128, 128, 128])
const slot = ref(1)
const card = ref('')
const spool = shallowRef<Uint8Array>(new Uint8Array())
const sheets = computed(() => printSheets(spool.value))
const printText = computed(() => new TextDecoder().decode(spool.value).replace(/\r\n?/g, '\n'))
const page = ref(0)
const paper = ref<HTMLCanvasElement>()
const tape = computed(() => props.info[0])
const disk = computed(() => props.info[3])
const flag = (bit: number) => !!(disk.value & (1 << bit))
const modified = computed(() => recorded.value || drives.value.some((_, i) => flag(15 + i)))
const irq = computed(() => !!(props.info[7] & 1))
const ready = computed(() => !(props.info[7] & 2))
let disposed = false

type MediaChange =
  | { action: '替换磁带', name: string, bytes: Uint8Array, binary: boolean }
  | { action: '取出磁带' }
  | { action: '取出软盘', drive: number }
const discardDialog = ref<HTMLDialogElement>()
const pending = shallowRef<MediaChange>()

function choose(key: string) {
  panel.value = panel.value === key ? '' : key
  message.value = ''
}

function duration(ms: number) {
  const secs = Math.floor(ms / 1000)
  return Math.floor(secs / 60) + ':' + String(secs % 60).padStart(2, '0')
}

function act(fn: () => void) {
  message.value = ''
  try {
    fn()
    emit('refresh')
  } catch (e) { message.value = e instanceof Error ? e.message : String(e) }
}

function changeMedia(change: MediaChange) {
  // The running disk may have been written since the last display sample.
  const dirty = change.action === '取出软盘'
    ? props.vm.devices()[3] & (1 << (15 + change.drive))
    : recorded.value
  if (!dirty) return applyChange(change)
  if (!props.active) return
  pending.value = change
  props.vm.release_keys()
}

watch(pending, change => {
  if (change) discardDialog.value?.showModal()
}, { flush: 'post' })

function dismiss(confirmed = false) {
  const change = pending.value
  pending.value = undefined
  discardDialog.value?.close()
  if (confirmed && change) applyChange(change)
}

function applyChange(change: MediaChange) {
  act(() => {
    if (change.action === '取出软盘') {
      props.vm.disk_eject(change.drive)
      drives.value[change.drive].name = ''
      return
    }
    if (change.action === '替换磁带') {
      applesoft.value = props.vm.load_tape(change.bytes, change.binary)
      tapeName.value = change.name
    } else {
      props.vm.tape_action('eject')
      applesoft.value = false
      tapeName.value = ''
    }
    recorded.value = false
  })
}

function save(name: string, bytes: Uint8Array | Blob, mime = 'application/octet-stream') {
  const data = bytes instanceof Blob ? bytes : new Blob([new Uint8Array(bytes)], { type: mime })
  if (!data.size) throw new Error('没有可导出的数据')
  const url = URL.createObjectURL(data)
  const link = document.createElement('a')
  link.href = url
  link.download = name
  link.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 30000)
}

async function importFile(event: Event, kind: 'tape' | 'card' | number) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file || loading.value) return
  loading.value = true
  try {
    const bytes = new Uint8Array(await file.arrayBuffer())
    if (disposed) return
    const ext = file.name.split('.').pop()!.toLowerCase()
    if (kind === 'tape') {
      return changeMedia({ action: '替换磁带', name: file.name, bytes, binary: ext === 'bin' })
    }
    act(() => {
      if (kind === 'card') {
        props.vm.card(slot.value, 'rom', bytes)
        card.value = file.name
      } else {
        props.vm.disk_mount(kind, ext, bytes, drives.value[kind].protect)
        drives.value[kind].name = file.name
      }
    })
  } catch (e) { message.value = String(e) }
  finally { loading.value = false }
}

function transport(op: string) {
  act(() => {
    props.vm.tape_action(op)
    if (op === 'record') {
      recorded.value = true
      tapeName.value ||= '新录音'
    }
  })
}

function exportTape(raw: boolean) {
  act(() => {
    const name = tapeName.value.replace(/\.[^.]*$/, '') || 'recec'
    if (raw) return save(name + '.pulse', props.vm.tape_raw())
    const wav = props.vm.tape_wav()
    const parts: Blob[] = []
    try {
      for (let chunk = wav.next_chunk(); chunk.length; chunk = wav.next_chunk()) {
        parts.push(new Blob([new Uint8Array(chunk)]))
      }
      save(name + '.wav', new Blob(parts, { type: 'audio/wav' }))
    } finally { wav.free() }
  })
}

function pins(change: 'irq' | 'rdy' | 'nmi' | 'so') {
  const line = change === 'irq' ? !irq.value : irq.value
  const run = change === 'rdy' ? !ready.value : ready.value
  props.vm.pins(line, change === 'nmi', run, change === 'so')
  if (change === 'nmi' || change === 'so') props.vm.pins(line, false, run, false)
  emit('refresh')
}
function reset(test: boolean) {
  props.vm.pins(false, false, true, false)
  emit('reboot', false, test)
}

function keepRecording(e: BeforeUnloadEvent) {
  e.preventDefault()
  e.returnValue = true
}
watch(() => props.active, active => {
  if (!active) dismiss()
})
watch(modified, dirty => {
  if (dirty) window.addEventListener('beforeunload', keepRecording)
  else window.removeEventListener('beforeunload', keepRecording)
})
watch(() => props.info[5], () => {
  spool.value = props.vm.printout()
  page.value = Math.max(0, sheets.value.length - 1)
})
watchPostEffect(() => {
  if (panel.value !== 'expansion' || !paper.value) return
  const sheet = sheets.value[page.value]
  if (!sheet) return
  drawSheet(paper.value, sheet)
  const viewport = paper.value.parentElement!
  viewport.scrollTop = page.value === sheets.value.length - 1 ? viewport.scrollHeight : 0
})
function savePaper() {
  const name = 'recec-' + (page.value + 1) + '.png'
  paper.value?.toBlob(blob => { if (blob) save(name, blob) })
}
onMounted(() => emit('refresh'))
onBeforeUnmount(() => {
  disposed = true
  window.removeEventListener('beforeunload', keepRecording)
})
</script>

<template>
  <section v-if="active" class="devices" aria-label="外设与主板">
    <div class="tabs">
      <button v-for="[id, label, icon] in tabs" :key="id" :data-testid="'tab-' + id"
        :aria-expanded="panel === id" @click="choose(id)">
        <component :is="icon" />{{ label }}
        <i v-if="id === 'tape' && tape || id === 'disk' && flag(9)" :class="{ rec: id === 'tape' && tape === 2 }"></i>
      </button>
    </div>
    <div v-show="panel" class="tray">
      <div v-show="panel === 'tape'">
        <div class="line">
          <strong>{{ tapeName || '未装入磁带' }}</strong>
          <span :class="{ danger: tape === 2 }">{{ ['已停止','播放中','录音中'][tape] }}</span>
          <code>{{ duration(info[1]) }} / {{ duration(info[2]) }}</code>
        </div>
        <progress :value="info[1]" :max="info[2] || 1" aria-label="磁带位置"></progress>
        <div class="line controls">
          <label :class="{ disabled: loading || tape !== 0 }"><FolderOpen />装入
            <input data-testid="tape-file" type="file" accept=".wav,.pulse,.bin" :disabled="loading || tape !== 0" @change="importFile($event, 'tape')">
          </label>
          <button data-testid="tape-rewind" :disabled="!tapeName || tape === 2" @click="transport('rewind')"><Rewind />倒带</button>
          <button data-testid="tape-play" :disabled="loading || !info[2] || tape !== 0" @click="transport('play')"><Play />播放</button>
          <button v-if="applesoft" :disabled="loading || tape !== 0" @click="transport('applesoft')"
            title="在 BASIC 的 ] 提示符下倒带并执行 CALL 55497">Apple II LOAD</button>
          <button data-testid="tape-stop" :disabled="!tape" @click="transport('stop')"><Square />停止</button>
          <button data-testid="tape-record" :disabled="loading || !!tape" @click="transport('record')"><Circle class="danger" fill="currentColor" />{{ info[2] ? '续录' : '录音' }}</button>
          <button data-testid="tape-eject" :disabled="loading || !tapeName || !!tape" @click="changeMedia({ action: '取出磁带' })"><Eject />取出</button>
        </div>
        <div class="line controls">
          <button data-testid="tape-export" :disabled="!info[2] || tape === 2" @click="exportTape(false)"><Download />WAV</button>
          <button data-testid="tape-raw" :disabled="!info[2] || tape === 2" @click="exportTape(true)"><Download />原始脉冲</button>
        </div>
      </div>
      <div v-show="panel === 'disk'">
        <div v-for="(drive, i) in drives" :key="i" class="line controls drive">
          <code>D{{ i+1 }}</code>
          <strong>{{ drive.name || '空驱动器' }}{{ flag(15+i) ? ' · 已修改' : '' }}</strong>
          <template v-if="!drive.name">
            <label class="check"><input type="checkbox" v-model="drive.protect">写保护</label>
            <label :class="{ disabled: loading }"><FolderOpen />装盘
              <input type="file" :disabled="loading" :data-testid="'disk-file-' + i" accept=".dsk,.do,.po,.nib,.woz,.woz1,.woz2" @change="importFile($event, i)">
            </label>
          </template>
          <template v-else>
            <span>{{ flag(13+i) ? '只读' : '可写' }}</span>
            <button :data-testid="'disk-export-' + i" @click="act(() => save(drive.name, vm.disk_export(i)))"><Download />导出</button>
            <button :data-testid="'disk-eject-' + i" @click="changeMedia({ action: '取出软盘', drive: i })"><Eject />取出</button>
          </template>
        </div>
        <div v-if="flag(8) && drives.length === 1" class="line">
          <code>S6 · D2</code>未连接
        </div>
        <div v-else class="line">
          <code>S6 · D{{ flag(8) ? 2 : 1 }} · TRACK {{ (disk & 255) / 4 }}</code>
          {{ !flag(9) ? '停转' : flag(10) ? '写入中' : '旋转中' }}
        </div>
      </div>
      <GamePort v-show="panel === 'pad'" v-model:mode="padMode" v-model:manual="manualAxes"
        @change="(axes, mask) => vm.game_port(axes, mask)" />
      <div v-show="panel === 'expansion'">
        <div class="line controls">
          <select v-model="slot" aria-label="扩展槽号" :disabled="!!card">
            <option v-for="n in [1,2,4,5,7]" :value="n" :key="n">槽位 {{ n }}</option>
          </select>
          <template v-if="!card">
            <button data-testid="printer-connect" @click="act(() => { vm.card(slot,'printer',[]); card = 'MX-80 III 兼容打印机' })"><Printer />连接打印机</button>
            <label><FolderOpen />装入 ROM 卡<input type="file" accept=".bin,.rom" @change="importFile($event,'card')"></label>
          </template>
          <template v-else>
            <strong>{{ card }}</strong>
            <button @click="act(() => { vm.card(slot,'eject',[]); card = '' })"><X />断开</button>
          </template>
        </div>
        <div v-if="sheets.length" class="paper">
          <canvas ref="paper" data-testid="print-paper" aria-label="打印预览"></canvas>
        </div>
        <pre v-else data-testid="printout">{{ printText || '打印缓冲区为空' }}</pre>
        <div class="line controls">
          <template v-if="sheets.length">
            <select v-if="sheets.length > 1" v-model="page" aria-label="打印页">
              <option v-for="n in sheets.length" :key="n" :value="n - 1">第 {{ n }} 页</option>
            </select>
            <button data-testid="print-png" @click="savePaper"><Download />保存图片</button>
            <button data-testid="print-raw" @click="save('recec.prn', spool)"><Download />保存原始数据</button>
          </template>
          <button v-else :disabled="!spool.length" @click="save('recec.txt', spool, 'text/plain')"><Download />保存文本</button>
          <button data-testid="print-clear" :disabled="!spool.length" @click="act(() => vm.clear_printout())">清空</button>
        </div>
      </div>
      <div v-show="panel === 'board'">
        <div class="line controls">
          <button data-testid="warm-reset" @click="reset(false)"><RotateCcw />热复位</button>
          <button data-testid="self-test" @click="reset(true)">复位 + TEST</button>
          <button data-testid="caps" :aria-pressed="caps" @click="caps = !caps">大写锁定 {{ caps ? '开' : '关' }}</button>
        </div>
        <div class="line controls">
          <button :aria-pressed="irq" @click="pins('irq')">IRQ {{ irq ? '低' : '高' }}</button>
          <button @click="pins('nmi')">NMI 脉冲</button>
          <button :aria-pressed="!ready" @click="pins('rdy')">RDY {{ ready ? '高' : '低' }}</button>
          <button @click="pins('so')">SO 脉冲</button>
          <code>AN3…0 {{ info[4].toString(2).padStart(4,'0') }}</code>
        </div>
        <div v-if="ia" class="line controls mapping">
          <strong>IA 辅助内存映射</strong>
          <button data-testid="iie-memory" :aria-pressed="iieMemory" @click="toggleMapping">
            {{ iieMemory ? 'IIe 全内存' : 'CEC-I 固件兼容' }} ⇄
          </button>
        </div>
      </div>
      <p v-if="message" class="danger" aria-live="polite">{{ message }}</p>
    </div>
    <dialog ref="discardDialog" aria-labelledby="discard-title" aria-describedby="discard-detail"
      @cancel.prevent="dismiss()" @click.self="dismiss()" @keydown.stop @paste.stop>
      <article>
        <h2 id="discard-title">{{ pending?.action }}？</h2>
        <p id="discard-detail">{{ pending?.action === '取出软盘'
          ? `D${pending.drive + 1} 中未导出的软盘修改将丢失。` : '未导出的录音将丢失。' }}</p>
        <div class="line controls">
          <button @click="dismiss()">取消</button>
          <button class="danger" @click="dismiss(true)">{{ pending?.action }}</button>
        </div>
      </article>
    </dialog>
  </section>
</template>

<style scoped>
.devices {
  margin-top: 16px; background: var(--paper); border: 1px solid #d1d0c4;
  border-radius: 14px; box-shadow: 0 2px 4px #35341e09; color: #51554c; font-size: 14px;
}
.tabs { display: grid; grid-template-columns: repeat(5,minmax(0,1fr)); gap: 4px; padding: 6px }
.tabs button { border-radius: 9px; height: 40px; font-weight: 550; position: relative }
.tabs button:hover { background: #f5f4ed }
.tabs button[aria-expanded=true], .controls button[aria-pressed=true] {
  color: #b53d14; background: #fff0e4; box-shadow: inset 0 0 0 1px #edb392;
}
.tabs i { width: 7px; height: 7px; position: absolute; right: 10%; top: 15%; border-radius: 100%; background: #35a068 }
.tabs .rec { background: #e04420 }
.tray { margin: 0 18px; padding: 18px 0; border-top: 1px solid var(--rule); font-size: 13px }
.line { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; min-height: 27px }
.line + .line { margin-top: 12px }
dialog .controls { justify-content: flex-end; margin-top: 18px }
.mapping { margin-top: 14px; padding-top: 14px; border-top: 1px solid var(--rule) }
strong { margin-right: auto; color: #2d322b; overflow-wrap: anywhere; font-size: 14px }
code { font: 500 13px var(--mono) }
progress { width: 100%; display: block; height: 7px; accent-color: #da5625; margin: 8px 0 15px }
.controls button, .controls label, select {
  display: inline-flex; align-items: center; gap: 5px; padding: 0 11px; height: 35px; border-radius: 7px;
  border: 1px solid #cfcec2; background: linear-gradient(#fff,#f5f4ee); box-shadow: 0 1px 0 #dddbcf; cursor: pointer;
}
.controls .check { background: none; border: none; box-shadow: none; padding: 0 }
.controls svg { width: 15px; height: 15px }
.controls button:disabled, .controls .disabled { opacity: 0.5; cursor: default; color: inherit }
input[type=file] { position: absolute; width: 1px; height: 1px; opacity: 0 }
label:focus-within { outline: 2px solid #ce5c2c }
.controls label:hover { color: #c74214 }
p { margin: 12px 0 0; line-height: 1.7; color: #686b62; overflow-wrap: anywhere }
.danger { color: #bb3415 }
pre { padding: 12px; background: #f3f3eb; border: 1px solid var(--rule); min-height: 60px; max-height: 175px;
  white-space: pre-wrap; overflow: auto; overflow-wrap: anywhere; font: 14px/1.45 var(--mono); border-radius: 8px }
.paper { overflow: auto; background: white; border: 1px solid var(--rule); border-radius: 8px;
  margin: 13px 0; max-height: 250px }
.paper canvas { display: block; image-rendering: pixelated }
@container (max-width: 520px) {
  .tabs button { flex-direction: column; gap: 2px; font-size: 12px; height: 49px }
  .tray { margin: 0 12px; padding: 13px 0 }
  .line { gap: 8px }
  .controls button, .controls label { padding-inline: 8px }
  .drive { padding-block: 4px }
  .drive strong { max-width: calc(100% - 35px) }
}
</style>
