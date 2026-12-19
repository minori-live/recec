import { computed, onMounted, onUnmounted, ref, shallowReactive, watch, type Ref } from 'vue'
import { SpeakerOutput } from './audio'
import init, { Machine } from './generated/recec_wasm'

// A running system belongs to a particular firmware set, even when two
// sets use exactly the same motherboard.
export const profiles = {
  'cec-i':     { model: 'CEC-I', version: '1.1' },
  'cec-i-121': { model: 'CEC-I', version: '1.21' },
  'cec-ia':    { model: 'CEC-IA', version: null },
  'cec-2000':  { model: 'CEC-2000', version: '3.0' },
} as const
export type Profile = keyof typeof profiles
interface Host {
  profile: Profile
  vm: Machine
  info: Uint32Array
  playing: boolean
  caps: boolean
  error: string
}

export const phosphors = {
  green: { name: '荧光绿', ink: 0x9bffad, bg: 0x081911, dot: '#4ab86f' },
  amber: { name: '琥珀橙', ink: 0xffbf60, bg: 0x21150c, dot: '#f39b34' },
  white: { name: '暖白', ink: 0xfffae5, bg: 0x171916, dot: '#eae7da' },
}
export type Phosphor = keyof typeof phosphors

type Monitor = 'mono' | 'color'

const romBase = import.meta.env.BASE_URL + 'roms/'
async function fetchFile(file: string) {
  const response = await fetch(romBase + file, { cache: 'no-store' })
  if (!response.ok) throw new Error(`${file} 加载失败（HTTP ${response.status}）`)
  return response
}

async function firmware(profile: Profile) {
  const { model, version } = profiles[profile]
  const dir = profile === 'cec-i' ? '' : profile + '/'
  const manifest = await (await fetchFile(dir + 'manifest.json')).json()
  const versioned = profile === 'cec-i-121' || profile === 'cec-2000'
  if (manifest.model !== model || manifest.layout !== 'CEC-I' ||
      (versioned && manifest.version !== version)) {
    throw new Error(model + ' 的 ROM 清单与当前配置不匹配')
  }
  const chips = ['u7', 'u35', 'u13', 'u26', 'u33', 'u34']
  const custom = chips.some(chip => manifest.chips[chip].origin === 'local')
  const [rom1, rom2, font, keyboard, even, odd] = await Promise.all(chips.map(async chip => {
    const response = await fetchFile(dir + chip + '.bin')
    return new Uint8Array(await response.arrayBuffer())
  }))
  const images = [rom1, rom2, font, keyboard, even, odd] as const
  const boot = { 'CEC-I': Machine.boot, 'CEC-IA': Machine.boot_ia, 'CEC-2000': Machine.boot_2000 }
  return { custom, boot: () => boot[model](...images) }
}

function surface(machine: Machine, canvas: HTMLCanvasElement) {
  canvas.width = machine.width
  canvas.height = machine.height
  const ctx = canvas.getContext('2d', { alpha: false })!
  const image = ctx.createImageData(canvas.width, canvas.height)
  return (memory: WebAssembly.Memory, monitor: Monitor, color: Phosphor) => {
    const { ink, bg } = phosphors[color]
    const offset = machine.frame(monitor === 'color', ink, bg)
    // Construct the view after the call so WASM memory growth cannot detach it.
    image.data.set(new Uint8Array(memory.buffer, offset, image.data.length))
    ctx.putImageData(image, 0, 0)
  }
}

export function useBench(canvas: Ref<HTMLCanvasElement | null>) {
  // Never proxy a wasm-bindgen instance. Each host lives until page teardown,
  // but only the foreground machine gets CPU cycles or audio callbacks.
  const profile = ref<Profile>('cec-i')
  const model = computed(() => profiles[profile.value].model)
  const available = ref<Profile[]>([])
  const hosts = shallowReactive<Host[]>([])
  const host = computed(() => hosts.find(h => h.profile === profile.value))
  const systemMachine = computed(() => host.value?.vm)
  const audio = new SpeakerOutput()
  const audible = ref(false)
  const soundError = ref('')
  const caps = computed({
    get: () => host.value?.caps ?? true,
    set: value => { if (host.value) host.value.caps = value },
  })
  const customBase = ref(false)
  let draw: ReturnType<typeof surface>
  let memory: WebAssembly.Memory
  let animation = 0
  let pump: MessageChannel | undefined
  let disposed = false
  let previous = 0
  let remainder = 0
  let lastSample = 0

  const ready = ref(false)
  const error = ref('')
  const running = ref(false)
  const mode = ref('')
  const monitor = ref<Monitor>('mono')
  const signal = ref('')
  const color = ref<Phosphor>('green')
  const speed = ref<number | 'unlimited'>(1)
  const cycles = ref(0)
  const registers = ref<string[]>([])

  function sample() {
    const machine = systemMachine.value
    if (!machine) return
    mode.value = machine.mode
    signal.value = mode.value.startsWith('TEXT') ? '文字消色' : machine.color_enabled ? 'PAL 彩色' : '硬件消色'
    cycles.value = machine.cycles
    if (host.value) refreshDevices(host.value)
    registers.value = Array.from(machine.registers(), (n, i) =>
      n.toString(16).padStart(i === 0 ? 4 : 2, '0').toUpperCase())
  }

  function refreshDevices(h: Host) {
    h.info = h.vm.devices()
  }

  async function toggleSound() {
    soundError.value = ''
    try {
      if (!audible.value) await audio.open()
      if (disposed) return
      audible.value = !audible.value
      systemMachine.value?.audio_enable(audible.value)
      audio.flush()
    } catch (err) { soundError.value = String(err) }
  }

  function paint() {
    if (systemMachine.value) draw(memory, monitor.value, color.value)
  }

  function stopClock() {
    cancelAnimationFrame(animation)
    pump?.port1.close()
    pump?.port2.close()
    pump = undefined
    audio.flush()
  }

  function fail(cause: unknown) {
    stopClock()
    running.value = false
    error.value = cause instanceof Error ? cause.message : String(cause)
  }

  // Yield to input and rendering between slices. Display refresh never sets
  // a target number of CPU cycles in unlimited mode.
  function runUnlimited(machine: Machine) {
    const channel = new MessageChannel()
    channel.port1.onmessage = () => {
      if (pump !== channel) return
      try {
        const until = performance.now() + 4
        do {
          machine.run(16384)
        } while (performance.now() < until)
        channel.port2.postMessage(null)
      } catch (cause) { fail(cause) }
    }
    channel.port2.postMessage(null)
    return channel
  }

  function frame(now: number) {
    const machine = systemMachine.value
    if (!machine || !running.value) return
    try {
      const elapsed = Math.max(0, Math.min(50, now - previous))
      previous = now
      const rate = speed.value
      if (rate !== 'unlimited') {
        // Target 1.023 MHz. Carry instruction overshoot into the next budget.
        remainder += elapsed * 1023 * rate
        if (remainder >= 1) remainder -= machine.run(Math.floor(remainder))
      }
      if (audible.value) {
        const samples = machine.samples()
        // Fit the generated 48 kHz audio to the actual display interval.
        audio.push(samples, rate === 'unlimited' ? samples.length / (48 * Math.max(1, elapsed)) : rate)
      }
      paint()
      if (now - lastSample >= 120) {
        sample()
        lastSample = now
      }
      animation = requestAnimationFrame(frame)
    } catch (cause) { fail(cause) }
  }

  function syncClock() {
    stopClock()
    const machine = systemMachine.value
    if (!machine) return
    remainder = 0
    if (audible.value) machine.samples()
    if (!running.value || document.hidden) return
    previous = performance.now()
    if (speed.value === 'unlimited') pump = runUnlimited(machine)
    animation = requestAnimationFrame(frame)
  }

  function play(active: boolean) {
    running.value = active
    syncClock()
    if (!active) {
      paint()
      sample()
    }
  }

  function selectProfile(next: Profile) {
    if (!ready.value || profile.value === next || !available.value.includes(next)) return
    if (host.value) {
      host.value.playing = running.value
      host.value.error = error.value
      host.value.vm.release_keys()
    }
    play(false)
    profile.value = next
    void boot()
  }

  function reboot(cold = false, test = false) {
    const machine = systemMachine.value
    if (!machine) return
    const active = running.value || !!error.value
    play(false)
    error.value = ''
    machine.reboot(cold, test)
    machine.audio_enable(audible.value)
    paint()
    sample()
    play(active)
  }

  function step() {
    const machine = systemMachine.value
    if (!machine) return
    play(false)
    try {
      machine.step()
      paint()
      sample()
    } catch (cause) { fail(cause) }
  }

  function type(text: string) {
    const encoded = text.replace(/\r?\n/g, '\r')
    systemMachine.value?.type_bytes(new TextEncoder().encode(caps.value ? encoded.toUpperCase() : encoded))
  }

  watch([monitor, color], paint)
  watch(speed, syncClock)
  async function boot() {
    error.value = ''
    ready.value = false
    cycles.value = 0
    registers.value = []
    mode.value = ''
    canvas.value?.getContext('2d', { alpha: false })?.clearRect(0, 0, canvas.value.width, canvas.value.height)
    try {
      if (!memory) {
        memory = (await init()).memory
        if (disposed) return
      }
      if (!available.value.length) {
        available.value = await (await fetchFile('available.json')).json()
      }
      let target = host.value
      if (!target) {
        const images = await firmware(profile.value)
        if (disposed) return
        if (profile.value === 'cec-i') customBase.value = images.custom
        const vm = images.boot()
        target = shallowReactive({ profile: profile.value, vm, playing: true, caps: true, info: vm.devices(), error: '' })
        hosts.push(target)
      }
      target.vm.audio_enable(audible.value)
      draw = surface(target.vm, canvas.value!)
      error.value = target.error
      ready.value = true
      paint()
      sample()
      play(target.playing)
    } catch (cause) {
      ready.value = !!memory
      fail(cause)
    }
  }
  onMounted(() => {
    document.addEventListener('visibilitychange', syncClock)
    void boot()
  })
  onUnmounted(() => {
    disposed = true
    document.removeEventListener('visibilitychange', syncClock)
    stopClock()
    audio.dispose()
    for (const h of hosts) h.vm.free()
  })

  return {
    ready, error, running, speed, monitor, signal, color, cycles, registers,
    step, mode, type, key: (address: number) => systemMachine.value?.key(address),
    audible, soundError, toggleSound, systemMachine, hosts, refreshDevices, reboot, caps,
    model, profile, available, customBase, selectProfile,
    toggle: () => play(!running.value),
    retry: () => systemMachine.value ? reboot(true) : boot(),
  }
}
