import assert from 'node:assert/strict'
import { resolve } from 'node:path'
import { chromium } from 'playwright'
import { preview } from 'vite'

const phone = { width: 375, height: 667 }
const zero = { top: 0, right: 0, bottom: 0, left: 0 }
const portrait = { ...zero, top: 72, bottom: 34 }
const landscape = { top: 24, right: 56, bottom: 20, left: 44 }

async function boot(page, url) {
  await page.goto(url, { waitUntil: 'domcontentloaded' })
  await page.locator('script#toy-sdk').waitFor({ state: 'attached' })
  await page.locator('canvas[width="280"][height="192"]').waitFor()
  await page.waitForFunction(() => {
    const text = document.querySelector('[data-testid="cycles"]').innerText
    return Number(text.replaceAll(',', '')) > 0
  })
}

async function checkLayout(page, area) {
  // The emulator scrolls vertically. Only the header and modal must fit at once.
  await page.getByRole('button', { name: '快捷键' }).click()
  const dialog = page.getByRole('dialog', { name: '键盘快捷键' })
  await dialog.waitFor()
  const outside = await page.locator('.navbar, .brand, header button, dialog[open]').evaluateAll(
    (nodes, { top, right, bottom, left }) => nodes.filter(node => {
      const box = node.getBoundingClientRect()
      return !box.width || !box.height || box.left < left || box.top < top ||
        box.right > innerWidth - right || box.bottom > innerHeight - bottom
    }).map(node => node.className || node.tagName), area)
  assert.deepEqual(outside, [], `controls outside safe area ${JSON.stringify(area)}`)
  assert.ok(await page.locator('#app').evaluate(app => app.scrollWidth <= app.clientWidth))
  await dialog.getByRole('button', { name: '关闭' }).click()
}

async function checkPublisher(page, url) {
  // The mobile publisher grants neither form submission nor native confirm().
  await page.setViewportSize({ width: 375, height: 732 })
  await page.setContent(`<iframe style="position:fixed;inset:0;border:0;width:100%;height:100%"
    sandbox="allow-scripts allow-same-origin allow-downloads allow-pointer-lock"
    src="${url}?preview=1&mobile=1&theme=light"></iframe>`)
  const frame = page.frames()[1]
  assert.ok(frame.url().startsWith(url), frame.url())
  await frame.getByTestId('pause').waitFor()
  await checkLayout(frame, { ...zero, top: 87 })
  assert.equal(await frame.getByRole('button', { name: '全屏' }).count(), 0)
  await frame.waitForFunction(() => Number(document.querySelector('[data-testid="cycles"]').innerText.replaceAll(',', '')) > 3000000)
  const input = frame.getByLabel('向学习机发送一行')
  await input.fill('HGR')
  await input.press('Enter')
  await frame.getByText('HGR+TEXT', { exact: true }).waitFor()
  await input.fill('TEXT')
  await frame.getByRole('button', { name: /发送/ }).click()
  await frame.getByText('TEXT', { exact: true }).waitFor()

  const click = id => frame.getByTestId(id).click()
  await click('tab-tape')
  await click('tape-record')
  await click('tape-stop')
  await click('tape-eject')
  await frame.getByRole('button', { name: '取消' }).click()
  await frame.getByText('新录音').waitFor()
  await click('tape-eject')
  await frame.getByRole('button', { name: '取出磁带' }).click()
  await frame.getByText('未装入磁带').waitFor()
}

assert.ok(process.argv[2], 'Pass the extracted Toy ZIP directory')
const server = await preview({
  configFile: false,
  base: '/preview/nested/',
  build: { outDir: resolve(process.argv[2]) },
  preview: { host: '127.0.0.1', port: 0 },
})

let browser
try {
  browser = await chromium.launch({ executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH })
  const context = await browser.newContext({ viewport: phone })
  const page = await context.newPage()
  const url = server.resolvedUrls.local[0]
  const errors = []
  context.on('weberror', error => errors.push(error.error().message))
  context.on('response', response => {
    if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`)
  })

  const sdk = Promise.withResolvers()
  let supported = true
  await context.route('**/toy-sdk.js*', async route => {
    await sdk.promise
    await route.fulfill({
      contentType: 'application/javascript',
      body: `
        window.toy = {
          isSupport: async name => ${supported} && ['getContainerState', 'onContainerChange'].includes(name),
          getContainerState: async () => ({ safeArea: ${JSON.stringify(portrait)} }),
          onContainerChange(listener) {
            window.resizeToy = safeArea => listener({ safeArea })
            return () => delete window.resizeToy
          }
        }
      `,
    })
  })

  // A slow SDK must not block booting the packaged ROM and WASM.
  await boot(page, url)
  const header = page.locator('.navbar')
  const original = await header.boundingBox()
  sdk.resolve()
  await page.waitForFunction(() => !!window.resizeToy)
  await checkLayout(page, portrait)
  await page.setViewportSize({ width: 844, height: 390 })
  await page.evaluate(area => window.resizeToy(area), landscape)
  await checkLayout(page, landscape)
  await page.setViewportSize(phone)
  await page.evaluate(area => window.resizeToy(area), zero)
  assert.deepEqual(await header.boundingBox(), original)

  supported = false
  await page.setViewportSize({ width: 1280, height: 900 })
  for (const suffix of ['', '?preview=1']) {
    await boot(page, url + suffix)
    assert.equal((await header.boundingBox()).y, original.y)
    await checkLayout(page, zero)
  }
  await checkPublisher(await context.newPage(), url)
  assert.deepEqual(errors, [])
  console.log('Toy ZIP passed nested boot, late SDK, rotation and publisher preview checks')
} finally {
  await browser?.close()
  await server.close()
}
