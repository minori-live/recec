<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import {
  Activity, Camera, ChevronDown, Cpu, Keyboard, Maximize, Monitor, Pause, Play, RotateCcw, SlidersHorizontal,
  StepForward, Volume2, VolumeX, X,
} from '@lucide/vue'
import { phosphors, profiles, useBench, type Profile } from './bench'
import { keyAddress, panelKeys } from './keyboard'
import Devices from './Devices.vue'

const canvas = ref<HTMLCanvasElement | null>(null)
const lines = ref<Partial<Record<Profile, string>>>({})
const command = ref<HTMLInputElement>()
const display = ref<HTMLElement>()
const canFullscreen = document.fullscreenEnabled
const dialog = ref<HTMLDialogElement>()
const scanlines = ref(true)
const { ready, error, running, speed, monitor, signal, color, cycles, registers,
  systemMachine, hosts, refreshDevices, reboot, caps, toggleSound, audible, soundError,
  model, profile, available, customBase, selectProfile,
  mode, key, type, step, toggle, retry } = useBench(canvas)
const resolution = computed(() => {
  switch (mode.value.split('+')[0]) {
    case 'TEXT': return '40 × 24'
    case 'TEXT80': return '80 × 24'
    case 'LORES': return '40 × 48'
    case 'DLORES': return '80 × 48'
    case 'DHGR': return '560 × 192'
    default: return '280 × 192'
  }
})
const enabled = computed(() => ready.value && !error.value)
const screenBg = computed(() => monitor.value === 'mono'
  ? '#' + phosphors[color.value].bg.toString(16).padStart(6, '0')
  : '#000')
const state = computed(() => error.value ? '异常' : !ready.value ? '加载中' : running.value ? '运行中' : '已暂停')
const shortcuts = [
  ['直接向学习机输入', '键盘 / 粘贴'],
  ['提交一行', 'Enter'], ['退格', '← / Backspace'],
  ['中文 / 西文', 'Page Up / Down'], ['字母 / 拼音 / 区位', 'F1 / F2 / F3'],
  ['中断程序', 'Ctrl + C'],
  ['切换大写锁定', 'Caps Lock'], ['热复位', 'Ctrl + Backspace'],
  ['TEST 键', 'F7'],
  ['手柄方向', '↑ ↓ ← → / WASD'], ['手柄开关', 'J / K / L'],
]

function sendLine() {
  if (!command.value?.reportValidity()) return
  type((lines.value[profile.value] ?? '') + '\r')
  lines.value[profile.value] = ''
}

function press(code: string) {
  const address = keyAddress(code)
  if (address !== undefined) key(address)
  canvas.value?.focus({ preventScroll: true })
}

function paste(e: ClipboardEvent) {
  if (!enabled.value || dialog.value?.open || e.target instanceof HTMLInputElement) return
  const text = e.clipboardData?.getData('text/plain')
  if (text) {
    type(text)
    e.preventDefault()
  }
}

function showShortcuts() {
  releaseKeys()
  dialog.value?.showModal()
}

function screenshot() {
  if (!canvas.value || !ready.value) return
  const link = document.createElement('a')
  link.download = 'recec-' + profile.value + '-rom-' + cycles.value + '.png'
  link.href = canvas.value.toDataURL()
  link.click()
}

async function fullscreen() {
  if (document.fullscreenElement) await document.exitFullscreen()
  else await display.value?.requestFullscreen()
}

function handleKey(e: KeyboardEvent) {
  if (!enabled.value || e.defaultPrevented || dialog.value?.open || e.altKey || e.metaKey || e.isComposing ||
      e.target instanceof HTMLSelectElement || e.target instanceof HTMLInputElement) return
  if (e.target instanceof HTMLButtonElement && [' ', 'Enter'].includes(e.key)) return
  if (e.code === 'CapsLock' || (e.ctrlKey && e.code === 'Backspace')) {
    e.preventDefault()
    if (e.repeat) return
    if (e.code === 'CapsLock') caps.value = !caps.value
    else reboot(false)
    return
  }
  if (e.ctrlKey && (e.code === 'KeyV' || (e.code !== 'KeyC' && e.target !== canvas.value))) return
  // Tab remains available for navigating the control panel.
  if (e.code === 'Tab') return
  const shift = e.shiftKey || (e.key.length === 1 && '~!@#$%^&*()_+{}|:"<>?'.includes(e.key))
  const address = keyAddress(e.code, shift, e.ctrlKey)
  if (address !== undefined) {
    if (!e.repeat) systemMachine.value?.key_event(address | (caps.value ? 0 : 0x200), true)
  }
  else if (!e.ctrlKey && /^[ -~]$/.test(e.key)) type(e.key)
  else return
  if (e.target instanceof HTMLButtonElement) canvas.value?.focus({ preventScroll: true })
  e.preventDefault()
}
function handleRelease(e: KeyboardEvent) {
  const address = keyAddress(e.code)
  if (address !== undefined) systemMachine.value?.key_event(address, false)
}
function releaseKeys() { systemMachine.value?.release_keys() }
onMounted(() => {
  window.addEventListener('keydown', handleKey)
  window.addEventListener('keyup', handleRelease)
  window.addEventListener('blur', releaseKeys)
  window.addEventListener('paste', paste)
})
onUnmounted(() => {
  window.removeEventListener('keydown', handleKey)
  window.removeEventListener('keyup', handleRelease)
  window.removeEventListener('blur', releaseKeys)
  window.removeEventListener('paste', paste)
})
</script>

<template>
  <header>
    <div class="wrap navbar">
      <div class="brand"><img src="/recec.svg" alt="" width="34" height="31">recec</div>
      <h1>中华学习机模拟器</h1>
      <nav aria-label="帮助">
        <button @click="showShortcuts" aria-label="快捷键"><Keyboard /><span>快捷键</span></button>
      </nav>
    </div>
  </header>

  <main class="wrap">
    <section class="viewer" aria-label="模拟显示器">
      <div class="monitor">
        <div class="bezel">
          <div class="inner-rim">
            <div ref="display" class="display" :class="{ scanlines }">
              <div class="glass" :style="{ backgroundColor: screenBg }">
                <canvas ref="canvas" tabindex="0" :aria-label="model + ' 系统'" />
                <div v-if="error" role="alert">{{ error }}<button @click="retry">重试</button></div>
                <div v-else-if="!ready" class="loading">LOADING…</div>
              </div>
            </div>
          </div>
        </div>
        <div class="trim">
          <span class="rainbow" aria-hidden="true"></span>
          <strong>{{ model }}</strong><b>中华学习机</b>
          <span class="vent"></span>
          <span class="power" :class="{ on: ready && !error }">POWER</span>
        </div>
      </div>
      <div class="toolbar">
        <Monitor /><span>{{ resolution }}</span>
        <span class="format">{{ mode }}</span>
        <div class="spacer"></div>
        <button class="sound" data-testid="sound" :disabled="!systemMachine"
          :aria-pressed="audible" aria-label="扬声器" :title="audible ? '静音' : '开启扬声器'" @click="toggleSound">
          <Volume2 v-if="audible" /><VolumeX v-else />
        </button>
        <button data-testid="screenshot" :disabled="!enabled" @click="screenshot" title="保存 PNG 画面">
          <Camera />截图
        </button>
        <button v-if="canFullscreen" :disabled="!enabled" @click="fullscreen" title="全屏显示">
          <Maximize />全屏
        </button>
      </div>
      <p v-if="soundError">{{ soundError }}</p>
      <Devices v-for="h in hosts" :key="h.profile" :active="profile === h.profile" :vm="h.vm"
        :ia="h.profile === 'cec-ia'" :info="h.info" v-model:caps="h.caps" @refresh="refreshDevices(h)" @reboot="reboot" />
    </section>

    <aside aria-label="模拟器控制面板">
      <section>
        <div class="models" role="group" aria-label="学习机型号与固件">
          <button v-for="(p, id) in profiles" :key="id" :data-testid="id" :aria-pressed="profile === id"
            :disabled="!ready || !available.includes(id)" @click="selectProfile(id)">
            {{ p.model }}
            <small v-if="p.version">{{ id === 'cec-i' && customBase ? '本地' : p.version }}</small>
          </button>
        </div>
        <div class="heading">
          <SlidersHorizontal /><h2>运行控制</h2>
          <span class="status" :class="{ live: running }" role="status">{{ state }}</span>
        </div>
        <div class="buttons">
          <button data-testid="pause" class="primary" :disabled="!enabled" @click="toggle">
            <Pause v-if="running" fill="currentColor" /><Play v-else fill="currentColor" />{{ running ? '暂停' : '运行' }}
          </button>
          <button data-testid="step" :disabled="!enabled" @click="step" title="暂停并执行一条指令"><StepForward />单步</button>
          <button data-testid="reset" :disabled="!enabled" @click="reboot(true)" title="重新上电并清空内存"><RotateCcw />重置</button>
        </div>
      </section>

      <section class="keyboard">
        <div class="heading"><Keyboard /><h2>键盘输入</h2></div>
        <!-- Toy's preview sandbox blocks form submission, including submit.prevent. -->
        <div class="command">
          <input ref="command" aria-label="向学习机发送一行" :disabled="!enabled" v-model="lines[profile]" placeholder="PRINT 6*7"
            @keydown.enter="!$event.isComposing && sendLine()"
            spellcheck="false" autocapitalize="characters" autocomplete="off" pattern="[ -~]*" title="请输入 ASCII 字符">
          <button :disabled="!enabled" @click="sendLine">发送 ↵</button>
        </div>
        <div class="softkeys">
          <button v-for="[code, label] in panelKeys" :key="code" :disabled="!enabled"
            @click="press(code)">{{ label }}</button>
        </div>
      </section>

      <section>
        <div class="heading">
          <Monitor /><h2>显示设置</h2>
          <div class="monitor-type" role="group" aria-label="显示器类型">
            <button data-testid="mono" :aria-pressed="monitor === 'mono'" @click="monitor = 'mono'">单色</button>
            <button data-testid="color" :aria-pressed="monitor === 'color'" @click="monitor = 'color'">彩色</button>
          </div>
        </div>
        <div v-if="monitor === 'mono'" class="setting">
          <span>荧光色</span>
          <div class="colors" role="group" aria-label="荧光色">
            <button v-for="(tone, key) in phosphors" :key="key" :aria-pressed="color === key"
              :data-testid="key" @click="color = key">
              <i :style="{ background: tone.dot }"></i>{{ tone.name }}
            </button>
          </div>
        </div>
        <div v-else class="setting">
          <span>视频信号</span>
          <span class="signal" data-testid="signal" role="status"><Activity />{{ enabled ? signal : '—' }}</span>
        </div>
        <div class="setting">
          <span>CRT 扫描线</span>
          <button class="switch" data-testid="scanlines" aria-label="CRT 扫描线" :aria-pressed="scanlines"
            @click="scanlines = !scanlines"></button>
        </div>
      </section>

      <section class="processor">
        <div class="heading"><Cpu /><h2>处理器状态</h2><small>MOS 6502</small></div>
        <div class="registers">
          <div v-for="(name, i) in ['PC','A','X','Y','SP','P']" :key="name">
            <span>{{ name }}</span><strong>{{ registers[i] ?? '—' }}</strong>
          </div>
        </div>
        <div class="timing">
          <span>周期数</span><b data-testid="cycles">{{ cycles.toLocaleString('en-US') }}</b>
          <label class="speed">
            <select v-model="speed" aria-label="运行速度">
              <option v-for="mult in [0.25, 0.5, 1, 2, 4]" :key="mult" :value="mult">{{ mult }}× 速度</option>
              <option value="unlimited">不限速</option>
            </select>
            <ChevronDown />
          </label>
        </div>
      </section>
    </aside>
  </main>

  <dialog ref="dialog" aria-labelledby="help-title" @click.self="dialog?.close()">
    <article>
      <div class="heading">
        <h2 id="help-title">键盘快捷键</h2>
        <button aria-label="关闭" @click="dialog?.close()"><X /></button>
      </div>
      <div class="shortcut" v-for="[description, key] in shortcuts" :key="key">
        {{ description }}<kbd>{{ key }}</kbd>
      </div>
    </article>
  </dialog>
</template>
