<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'

const emit = defineEmits<{ change: [axes: number, buttons: number] }>()
const modes = { off: '断开', manual: '手动', keyboard: '键盘', pad: '手柄' } as const
export type GamePortMode = keyof typeof modes
const mode = defineModel<GamePortMode>('mode', { required: true })
const manual = defineModel<number[]>('manual', { required: true })
const disconnected = [255, 255, 255, 255]
const axes = ref(disconnected)
const buttons = ref(0)
const status = ref('')
const directions = [
  ['ArrowLeft', 'ArrowRight'], ['ArrowUp', 'ArrowDown'],
  ['KeyA', 'KeyD'], ['KeyW', 'KeyS'],
]
const actions = ['KeyJ', 'KeyK', 'KeyL']
const mapped = new Set([...directions.flat(), ...actions])
const held = new Set<string>()
let frame = 0

function update(values: number[], mask = 0, force = false) {
  if (!force && buttons.value === mask && values.every((v, i) => axes.value[i] === v)) return
  axes.value = values
  buttons.value = mask
  const packed = values.reduce((n, v, i) => n | (v << (8 * i)), 0)
  emit('change', packed >>> 0, mask)
}

function setAxis(index: number, e: Event) {
  const values = [...manual.value]
  values[index] = (e.target as HTMLInputElement).valueAsNumber
  manual.value = values
  update(values, buttons.value)
}

function press(index: number, down: boolean, pointer?: PointerEvent) {
  if (mode.value !== 'manual') return
  if (down && pointer) (pointer.currentTarget as HTMLElement).setPointerCapture(pointer.pointerId)
  const bit = 1 << index
  update(axes.value, down ? buttons.value | bit : buttons.value & ~bit)
}

function blocked() {
  return document.hidden || !!document.querySelector('dialog[open]') ||
    document.activeElement?.matches('input, textarea, select, [contenteditable=true]')
}

function keyboard(e: KeyboardEvent) {
  if (mode.value !== 'keyboard' || !mapped.has(e.code)) return
  if (e.type === 'keydown') {
    if (e.metaKey || e.ctrlKey || e.altKey || e.isComposing || blocked()) return
    held.add(e.code)
  } else if (!held.delete(e.code)) return
  e.preventDefault()
  e.stopPropagation()
  const values = directions.map(([low, high]) =>
    held.has(low) === held.has(high) ? 128 : held.has(low) ? 0 : 255)
  update(values, actions.reduce((mask, key, i) => mask | (Number(held.has(key)) << i), 0))
}

function pollPad() {
  let pad: Gamepad | undefined
  try {
    pad = navigator.getGamepads().find((p): p is Gamepad => !!p?.connected)
  } catch {
    status.value = '无法访问手柄'
    update(disconnected)
    return
  }
  if (!pad) {
    status.value = '未连接手柄'
    update(disconnected)
  } else {
    status.value = pad.id
    const resting = blocked() || !document.hasFocus()
    const values = directions.map((_, i) => {
      const value = resting ? 0 : pad.axes[i] ?? 0
      return Math.abs(value) < 0.08 ? 128 : Math.round((value + 1) * 127.5)
    })
    const mask = actions.reduce((bits, _, i) => bits | (Number(!!pad.buttons[i]?.pressed) << i), 0)
    update(values, resting ? 0 : mask)
  }
  frame = requestAnimationFrame(pollPad)
}

function release() {
  held.clear()
  if (mode.value === 'manual') update(axes.value)
  if (mode.value === 'keyboard' || mode.value === 'pad') update([128, 128, 128, 128])
}

function focusChanged() {
  if (blocked() && mode.value === 'keyboard') release()
}

watch(mode, () => {
  cancelAnimationFrame(frame)
  held.clear()
  if (mode.value === 'manual') update(manual.value, 0, true)
  else if (mode.value === 'keyboard') update([128, 128, 128, 128], 0, true)
  else update(disconnected, 0, true)
  if (mode.value === 'pad') pollPad()
}, { immediate: true })

onMounted(() => {
  window.addEventListener('keydown', keyboard, true)
  window.addEventListener('keyup', keyboard, true)
  window.addEventListener('blur', release)
  document.addEventListener('focusin', focusChanged)
})
onBeforeUnmount(() => {
  cancelAnimationFrame(frame)
  release()
  window.removeEventListener('keydown', keyboard, true)
  window.removeEventListener('keyup', keyboard, true)
  window.removeEventListener('blur', release)
  document.removeEventListener('focusin', focusChanged)
})
</script>

<template>
  <div class="game-port">
    <div class="pad-sources" role="group" aria-label="游戏接口输入">
      <button v-for="(name, id) in modes" :key="id" type="button" :aria-pressed="mode === id"
        :data-testid="'pad-' + id" @click="mode = id">{{ name }}</button>
    </div>
    <p v-if="mode === 'pad'" role="status">{{ status }}</p>
    <div class="axes">
      <label v-for="(value, i) in axes" :key="i">
        PDL{{ i }}
        <input type="range" min="0" max="255" :value="value" :disabled="mode !== 'manual'"
          :aria-label="'PDL' + i" @input="setAxis(i, $event)">
        <output>{{ value }}</output>
      </label>
    </div>
    <div class="switches">
      <button v-for="(_, i) in actions" :key="i" type="button" :disabled="mode !== 'manual'"
        :aria-pressed="!!(buttons & (1 << i))" @pointerdown="press(i, true, $event)"
        @lostpointercapture="press(i, false)" @pointercancel="press(i, false)" @pointerup="press(i, false)"
        @keydown.space.prevent="press(i, true)" @keyup.space.prevent="press(i, false)"
        @keydown.enter.prevent="press(i, true)" @keyup.enter.prevent="press(i, false)"
        @blur="press(i, false)" @contextmenu.prevent>
        <i aria-hidden="true"></i>SW{{ i }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.game-port { container-type: inline-size; font-size: 13px }
.pad-sources, .switches { display: flex; gap: 6px }
.game-port button {
  border-radius: 7px; height: 34px; padding: 0 12px; color: #53574f;
  background: #f8f8f1; border: 1px solid #d6d6ca;
}
.game-port button[aria-pressed=true] { border-color: #df6a3d; background: #fff1e7; color: #b73e17 }
.game-port button:not(:disabled):hover { border-color: #df6a3d }
.game-port p { color: var(--muted); margin: 12px 0; line-height: 1.55; overflow-wrap: anywhere }
.axes { margin-top: 12px; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 7px 24px }
.axes label { display: flex; align-items: center; font: 500 13px var(--mono); gap: 10px }
.axes input { min-width: 0; width: 100%; height: 24px; accent-color: var(--orange); margin: 0 }
.axes output { width: 3ch; flex-shrink: 0; text-align: right; color: var(--muted) }
.switches { margin-top: 12px }
.switches button { touch-action: none; user-select: none; font: 500 13px var(--mono) }
.switches button:disabled { cursor: default; opacity: 1 }
.switches i { height: 7px; width: 7px; border-radius: 50%; background: #bebfb4 }
.switches button[aria-pressed=true] i { background: var(--orange) }
@container (max-width: 435px) {
  .game-port button { flex: 1; padding-inline: 4px; height: 38px }
  .axes { grid-template-columns: minmax(0, 1fr) }
}
</style>
