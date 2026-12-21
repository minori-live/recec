import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { chromium } from 'playwright'
import { preview } from 'vite'

const frame = canvas => canvas.evaluate(el => el.toDataURL())
const waitForPalette = (page, mono) => page.waitForFunction(mono => {
  const el = document.querySelector('canvas')
  const rgba = el.getContext('2d').getImageData(0, 0, el.width, el.height).data
  const colors = new Set(new Uint32Array(rgba.buffer)).size
  return mono ? colors === 5 : colors > 16
}, mono)

async function checkBasic(page, canvas) {
  const roms = new URL('../dist/roms/', import.meta.url)
  const { chips } = JSON.parse(await readFile(new URL('manifest.json', roms), 'utf8'))
  if (Object.values(chips).some(chip => chip.origin === 'local')) return

  // Match the visible 7×8 cells against U13's active-low ASCII glyphs.
  const font = await readFile(new URL('u13.bin', roms))
  const glyphs = {}
  for (let code = 32; code < 127; code++) {
    const start = (code | 0x80) * 8
    const rows = font.subarray(start, start + 8).map(byte => ~byte & 0x7f)
    glyphs[String.fromCharCode(...rows)] = String.fromCharCode(code)
  }
  const waitForText = (pattern, columns = 40) => page.waitForFunction(({ glyphs, pattern, columns }) => {
    const canvas = document.querySelector('canvas')
    const { width } = canvas
    const scale = width / (7 * columns)
    const rgba = canvas.getContext('2d').getImageData(0, 0, width, 192).data
    let screen = ''
    for (let y = 0; y < 192; y += 8) {
      for (let x = 0; x < width; x += 7 * scale) {
        let glyph = ''
        for (let dy = 0; dy < 8; dy++) {
          let bits = 0
          for (let dx = 0; dx < 7; dx++) {
            if (rgba[4 * ((y + dy) * width + x + dx * scale) + 1] > 128) bits |= 1 << dx
          }
          glyph += String.fromCharCode(bits)
        }
        screen += glyphs[glyph] ?? '?'
      }
      screen += '\n'
    }
    return pattern.test(screen)
  }, { glyphs, pattern, columns }, { polling: 100 })

  await waitForText(/VERSION +1\.1.*^\]/ms)
  await canvas.focus()
  await page.keyboard.type('print 6*7')
  await page.keyboard.press('Enter')
  await waitForText(/^ *42 *$/m)
  const input = page.getByLabel('向学习机发送一行')
  await input.fill('POKE 49165,0:PRINT PEEK(49183)>=128')
  await input.press('Enter')
  await waitForText(/^ *1 *$/m)
  await page.getByText('TEXT', { exact: true }).waitFor()
  await input.fill('POKE 49164,0')
  await input.press('Enter')
  await input.fill('HGR:HCOLOR=1:HPLOT 0,40 TO 279,40')
  await input.press('Enter')
  await page.getByText('HGR+TEXT', { exact: true }).waitFor()
  // HGR clears the page before HPLOT starts. Wait for the stroke to reach the right edge.
  await page.waitForFunction(() => {
    const ctx = document.querySelector('canvas').getContext('2d')
    const row = ctx.getImageData(274, 40, 6, 1).data
    return row.some((value, i) => i % 4 === 1 && value > 128)
  })
  const button = id => page.getByTestId(id)
  await button('pause').click()
  const paused = await button('cycles').innerText()
  const mono = await frame(canvas)
  await button('color').click()
  assert.match(await button('signal').innerText(), /PAL 彩色/)
  assert.ok(await frame(canvas) !== mono, 'changing monitors should repaint the paused frame')
  assert.ok(await canvas.evaluate(el => {
    const row = el.getContext('2d').getImageData(0, 40, 280, 1).data
    let colored = 0
    for (let i = 0; i < row.length; i += 4) {
      if (row[i + 1] > Math.max(row[i], row[i + 2]) + 20) colored++
    }
    return colored > 100
  }), 'HCOLOR=1 should produce a green line')
  await button('mono').click()
  assert.ok(await frame(canvas) === mono, 'the paused monochrome frame should be restored')
  assert.equal(await button('cycles').innerText(), paused)
  await button('color').click()
  await button('pause').click()
  await input.fill('TEXT')
  await input.press('Enter')
  await page.getByText('TEXT', { exact: true }).waitFor()
  await button('signal').filter({ hasText: '文字消色' }).waitFor()
  await page.getByRole('button', { name: '中文', exact: true }).click()
  await button('signal').filter({ hasText: '硬件消色' }).waitFor()
  await page.waitForFunction(() => {
    const rgba = document.querySelector('canvas').getContext('2d').getImageData(0, 0, 280, 192).data
    let lit = 0
    for (let i = 0; i < rgba.length; i += 4) {
      if (rgba[i] !== rgba[i + 1] || rgba[i] !== rgba[i + 2]) return false
      if (rgba[i] > 128) lit++
    }
    return lit > 1000
  })
  await button('mono').click()
  await button('pause').click()
  await button('reset').click()
  await button('step').click()
  assert.equal(await button('cycles').innerText(), '7')
  assert.equal(await page.locator('.registers strong').first().innerText(), 'FA62')
  await button('tab-board').click()
  await page.getByRole('button', { name: 'RDY 高' }).click()
  await button('step').click()
  assert.equal(await button('cycles').innerText(), '8')
  assert.equal(await page.locator('.registers strong').first().innerText(), 'FA62')
  await button('reset').click()
  await page.getByRole('button', { name: 'RDY 高' }).waitFor()
  await button('step').click()
  assert.equal(await button('cycles').innerText(), '7')
  await button('tab-board').click()
  console.log('Reference ROM passed BASIC, PAL, Chinese color suppression and reset checks')
  await checkDevices(page, input, waitForText)
  const ia = JSON.parse(await readFile(new URL('cec-ia/manifest.json', roms), 'utf8'))
  assert.equal(ia.model, 'CEC-IA')
  if (Object.values(ia.chips).every(chip => chip.origin === 'reference')) {
    await checkModels(page, canvas, input, waitForText)
  }
}

async function checkModels(page, canvas, input, waitForText) {
  const button = id => page.getByTestId(id)
  const click = id => button(id).click()
  const mount = (drive, name) => button('disk-file-' + drive).setInputFiles({
    name, mimeType: 'application/octet-stream', buffer: Buffer.alloc(35 * 4096),
  })
  await click('pause')
  const original = await frame(canvas)
  const paused = await button('cycles').innerText()
  await click('tab-disk')
  assert.equal(await button('disk-file-1').count(), 0)
  await mount(0, 'first.dsk')
  await button('disk-export-0').waitFor()
  await page.getByLabel('运行速度').selectOption('4')
  await click('cec-ia')
  await page.locator('canvas[width="560"][height="192"]').waitFor()
  await waitForText(/VERSION +1\.1.*^\]/ms)
  await click('tab-disk')
  await button('disk-file-0').waitFor()
  await mount(1, 'second.dsk')
  await button('disk-export-1').waitFor()
  await click('tab-board')
  await click('iie-memory')
  assert.equal(await button('iie-memory').getAttribute('aria-pressed'), 'true')
  await click('iie-memory')
  const send = async line => {
    await input.fill(line)
    await input.press('Enter')
  }
  // Move the prompt up so BASIC won't scroll MAIN independently of AUX.
  // Set 80STORE, then use PAGE2 to put A in AUX and B in MAIN at the same address.
  await send('VTAB 1:POKE 49153,0:POKE 49237,0:POKE 1320,193:POKE 49236,0:POKE 1320,194:POKE 49165,0')
  await page.getByText('TEXT80', { exact: true }).waitFor()
  await waitForText(/^AB/m, 80)
  // Set all 16 colour codes, then enable graphics, LORES and double-width output.
  await send('FOR I=0 TO 15:POKE 1320+I,I:NEXT:POKE 49232,0:POKE 49238,0:POKE 49246,0')
  await page.getByText(/^DLORES/).waitFor()
  await waitForPalette(page, true)
  await click('color')
  await waitForPalette(page, false)
  await click('mono')
  // DHGR shifts the seven AUX dots first. Set bit 1 in AUX and bit 0 in MAIN.
  await send('POKE 49239,0:POKE 49237,0:POKE 8192,2:POKE 49236,0:POKE 8192,1')
  await page.getByText(/^DHGR/).waitFor()
  await page.waitForFunction(() => {
    const row = document.querySelector('canvas').getContext('2d').getImageData(0, 0, 14, 1).data
    for (let x = 0; x < 14; x++) {
      if ((row[4 * x + 1] > 128) !== (x === 1 || x === 7)) return false
    }
    return true
  })
  await click('pause')
  const ia = await frame(canvas)
  const iaCycles = await button('cycles').innerText()
  await click('cec-i')
  await page.getByText('first.dsk', { exact: true }).waitFor()
  assert.equal(await button('cycles').innerText(), paused)
  assert.ok(await frame(canvas) === original)
  await click('cec-ia')
  assert.equal(await button('cycles').innerText(), iaCycles)
  assert.ok(await frame(canvas) === ia)
  await click('tab-disk')
  await page.getByText('second.dsk', { exact: true }).waitFor()
  await page.setViewportSize({ width: 375, height: 812 })
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  await page.setViewportSize({ width: 1280, height: 900 })
  await click('cec-i')
  await checkVersions(page, canvas, input, waitForText)
  await page.getByLabel('运行速度').selectOption('1')
  console.log('CEC-I / CEC-IA passed isolated media, paused state, BASIC 80COL and dual-bank video checks')
}

async function checkVersions(page, canvas, input, waitForText) {
  const button = id => page.getByTestId(id)
  const click = id => button(id).click()
  const sets = JSON.parse(await readFile(new URL('../dist/roms/available.json', import.meta.url), 'utf8'))
  const original = await frame(canvas)
  const paused = await button('cycles').innerText()
  await input.fill('PRINT 11')
  for (const id of ['cec-i-121', 'cec-2000']) {
    assert.equal(await button(id).isEnabled(), sets.includes(id))
    if (!sets.includes(id)) continue
    await click(id)
    const expanded = id === 'cec-2000'
    await waitForText(expanded ? /VERSION +3\.0.*^\]/ms : /VERSION *1\.21.*^\]/ms)
    assert.equal(await input.inputValue(), '')
    await input.fill('PRINT PEEK(64100),PEEK(64435)')
    await input.press('Enter')
    await waitForText(expanded ? /^ *189 +6 *$/m : /^ *0 +234 *$/m)
    await click('tab-disk')
    assert.equal(await button('disk-file-1').count(), expanded ? 1 : 0)
    assert.equal(await button('disk-export-0').count(), 0)
    if (expanded) {
      // On a 3.0 boot the AUX text cells between MAIN characters should be blank.
      await input.fill('POKE 49165,0')
      await input.press('Enter')
      await waitForText(/^ \] P O K E   4 9 1 6 5 , 0 +$/m, 80)
      await input.fill('POKE 49164,0')
      await input.press('Enter')
      await page.getByText('TEXT', { exact: true }).waitFor()
      await click('tab-board')
      assert.equal(await button('iie-memory').count(), 0)
      await click('self-test')
      await waitForText(/MAINRAM +64K OK.*AUXRAM +64K OK.*ROM1 +32K OK.*ROM2 +32K OK.*CECWL +256K OK/s)
    }
    await click('pause')
    const snapshot = await frame(canvas)
    await input.fill(id)
    await click('cec-i')
    assert.equal(await button('cycles').innerText(), paused)
    assert.equal(await input.inputValue(), 'PRINT 11')
    assert.ok(await frame(canvas) === original)
    await page.getByText('first.dsk', { exact: true }).waitFor()
    await click(id)
    assert.equal(await input.inputValue(), id)
    assert.ok(await frame(canvas) === snapshot)
    await click('cec-i')
    console.log(id, 'passed firmware identification and independent session checks')
  }
}

async function checkDevices(page, input, waitForText) {
  const button = id => page.getByTestId(id)
  const send = async line => {
    await input.fill(line)
    await input.press('Enter')
  }
  const download = async id => {
    const pending = page.waitForEvent('download')
    await button(id).click()
    return readFile(await (await pending).path())
  }
  // Observe the ROM's boot beep reaching Web Audio, leaving playback intact.
  await page.evaluate(() => {
    const proto = AudioBufferSourceNode.prototype
    const start = proto.start
    proto.start = function (...args) {
      const result = start.apply(this, args)
      if (this.buffer.getChannelData(0).some(x => Math.abs(x) > 0.03)) {
        window.heardBootBeep = true
        proto.start = start
      }
      return result
    }
  })
  const speed = page.getByLabel('运行速度')
  await speed.selectOption('4')
  await button('sound').click()
  await page.locator('[data-testid="sound"][aria-pressed="true"]').waitFor()
  await button('pause').click()
  await waitForText(/VERSION +1\.1.*^\]/ms)
  assert.ok(await page.evaluate(() => window.heardBootBeep), 'speaker emitted no audio')
  await button('sound').click()

  await button('tab-expansion').click()
  await button('printer-connect').click()
  await send('PR#1:PRINT "CEC-I":PR#0')
  await button('printout').filter({ hasText: 'CEC-I' }).waitFor()
  await button('print-clear').click()
  await page.getByRole('button', { name: '中文', exact: true }).click()
  await page.getByText('HGR', { exact: true }).waitFor()
  await send('POKE 1659,1:PRINT "A":POKE 1659,0')
  await button('print-paper').waitFor()
  const raw = await download('print-raw')
  assert.equal(raw.length, 35)
  assert.deepEqual(raw.subarray(0, 5), Buffer.from([10, 27, 76, 9, 0]))
  assert.equal((await download('print-png')).toString('ascii', 1, 4), 'PNG')
  assert.ok(await button('print-paper').evaluate(canvas => {
    const pixels = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height)
    return pixels.data.some(value => value < 128)
  }), 'Chinese graphics printing should put ink on the page')
  await button('print-clear').click()
  await button('printout').filter({ hasText: '打印缓冲区为空' }).waitFor()
  await page.getByRole('button', { name: '西文', exact: true }).click()
  await page.getByText('TEXT', { exact: true }).waitFor()

  await button('tab-disk').click()
  const disk = Buffer.alloc(35 * 4096)
  disk.write('CEC-I', 256)
  await button('disk-file-0').setInputFiles({ name: 'blank.dsk', mimeType: 'application/octet-stream', buffer: disk })
  assert.deepEqual(await download('disk-export-0'), disk)
  await button('disk-eject-0').click()

  // Convert four bytes to tape, then load only the exported WAV via the ROM.
  await button('tab-tape').click()
  const tape = button('tape-file')
  await tape.setInputFiles({ name: 'probe.bin', mimeType: 'application/octet-stream', buffer: Buffer.from('CEC1') })
  const wav = await download('tape-export')
  assert.equal(wav.toString('ascii', 0, 4), 'RIFF')
  assert.ok(wav.length > 1024 * 1024)
  assert.equal(wav.readUInt32LE(40), wav.length - 44)
  await button('tape-eject').click()
  await tape.setInputFiles({ name: 'probe.wav', mimeType: 'audio/wav', buffer: wav })
  await send('CALL -151')
  await waitForText(/^\*/m)
  await send('2000.2003R')
  await waitForText(/WAITING/)
  await button('tape-play').click()
  await waitForText(/WAITING.*^\*/ms)
  await send('2000.2003')
  await waitForText(/^2000- 43 45 43 31/m)
  await speed.selectOption('1')
  console.log('Reference ROM passed Web Audio, printer, disk and WAV round-trip checks')
}

const server = await preview({
  root: fileURLToPath(new URL('..', import.meta.url)),
  configFile: false,
  // Serve the same relative build under an arbitrary directory on a static host.
  base: '/preview/nested/',
  preview: { host: '127.0.0.1', port: 0 },
})

let browser
try {
  browser = await chromium.launch({
    executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
  })
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } })
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('response', response => {
    if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`)
  })
  await page.goto(server.resolvedUrls.local[0])
  assert.equal(new URL(page.url()).pathname, '/preview/nested/')

  const button = id => page.getByTestId(id)
  const canvas = page.locator('canvas')
  const speed = page.getByLabel('运行速度')
  const cycles = async () => Number((await button('cycles').innerText()).replaceAll(',', ''))
  const waitForProgress = before => page.waitForFunction(start => {
    const text = document.querySelector('[data-testid="cycles"]').innerText
    return Number(text.replaceAll(',', '')) > start
  }, before)
  await page.locator('canvas[width="280"][height="192"]').waitFor()
  assert.equal(await button('mono').getAttribute('aria-pressed'), 'true')
  assert.equal(await speed.inputValue(), '1')
  await speed.selectOption({ label: '不限速' })
  assert.equal(await speed.inputValue(), 'unlimited')
  await waitForProgress(await cycles())

  await button('pause').click()
  const paused = await cycles()
  await button('step').click()
  const elapsed = (await cycles()) - paused
  assert.ok(elapsed >= 2 && elapsed <= 8, `single step advanced ${elapsed} clocks`)

  const green = await canvas.screenshot()
  await button('amber').click()
  assert.ok(!green.equals(await canvas.screenshot()), 'tint should change the paused display')
  await button('green').click()
  const scanlines = button('scanlines')
  const pressed = await scanlines.getAttribute('aria-pressed')
  await scanlines.click()
  assert.equal(await scanlines.getAttribute('aria-pressed'), String(pressed !== 'true'))
  assert.equal(await cycles(), paused + elapsed, 'display settings must not resume the CPU')

  const pending = page.waitForEvent('download')
  await button('screenshot').click()
  const download = await pending
  const png = await readFile(await download.path())
  assert.equal(png.subarray(0, 8).toString('hex'), '89504e470d0a1a0a')

  await page.getByRole('button', { name: '全屏' }).click()
  await page.waitForFunction(() => !!document.fullscreenElement)
  await page.evaluate(() => document.exitFullscreen())
  await page.getByRole('button', { name: '快捷键' }).click()
  await page.getByRole('dialog', { name: '键盘快捷键' }).getByRole('button', { name: '关闭' }).click()
  await speed.selectOption('1')
  assert.equal(await cycles(), paused + elapsed, 'changing speed must not resume the CPU')
  await button('pause').click()
  await waitForProgress(paused + elapsed)
  await checkBasic(page, canvas)
  await page.setViewportSize({ width: 375, height: 812 })
  await page.locator('canvas[width="280"][height="192"]').waitFor()
  const fits = await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)
  assert.ok(fits, 'the mobile layout should fit without horizontal scrolling')
  assert.deepEqual(errors, [])
  console.log('Browser checks passed for CPU controls, canvas, keyboard, PNG and mobile layout')
} finally {
  await browser?.close()
  await server.close()
}
