// MX-80 III commands used by the CEC Chinese ROM. Coordinates are in
// 1/120 inch horizontally and 1/216 inch vertically.
type Run = { x: number, y: number, pitch: 1 | 2 | 12, bytes: Uint8Array }
type Sheet = { width: number, height: number, runs: Run[] }
const columns = 960
const sheetHeight = 11 * 216

export function printSheets(data: Uint8Array): Sheet[] {
  if (!data.includes(0x1b)) return []
  const sheets: Sheet[] = []
  let x = 0, y = 0, feed = 36
  let graphics = false
  function append(bytes: Uint8Array, pitch: Run['pitch']) {
    let sheet = sheets.at(-1)
    if (!sheet || y >= sheetHeight) {
      if (y >= sheetHeight) y = 0
      sheet = { width: 0, height: 0, runs: [] }
      sheets.push(sheet)
    }
    sheet.runs.push({ x, y, pitch, bytes })
    x += bytes.length * pitch
    sheet.width = Math.min(columns, Math.max(sheet.width, x))
    sheet.height = Math.max(sheet.height, y + 24)
  }
  for (let i = 0; i < data.length;) {
    const byte = data[i++]
    if (byte === 0x1b) {
      const command = data[i++]
      if (command === 0x4c || command === 0x4b) { // ESC L / K
        graphics = true
        if (i + 2 > data.length) break
        const count = data[i] + 256 * data[i + 1]
        i += 2
        // A sample can end mid-band. Treat every payload byte as pin data,
        // including ESC, LF and CR, and resume on the next spool snapshot.
        append(data.subarray(i, i + count), command === 0x4c ? 1 : 2)
        i += count
      } else if (command === 0x33 || command === 0x41) { // ESC 3 / A
        feed = data[i++] * (command === 0x33 ? 1 : 3)
      }
    } else if (byte === 10 || byte === 13) {
      // U35 sends LF alone between passes. PR#n text uses CR.
      if (byte === 13 && data[i] === 10) i++
      x = 0
      y += feed
    } else if (byte >= 32 && byte < 127) {
      const start = i - 1
      while (data[i] >= 32 && data[i] < 127) i++
      append(data.subarray(start, i), 12) // 10 characters per inch
    }
  }
  return graphics ? sheets : []
}

export function drawSheet(canvas: HTMLCanvasElement, sheet: Sheet) {
  canvas.width = sheet.width * 2 + 24
  canvas.height = sheet.height + 24
  const ctx = canvas.getContext('2d')!
  ctx.fillStyle = '#fff'
  ctx.fillRect(0, 0, canvas.width, canvas.height)
  ctx.translate(12, 12)
  ctx.fillStyle = '#222'
  ctx.font = '24px monospace'
  for (const { x, y, pitch, bytes } of sheet.runs) {
    for (let i = 0; i < bytes.length; i++) {
      const col = x + i * pitch
      if (col >= columns) break
      if (pitch === 12) {
        ctx.fillText(String.fromCharCode(bytes[i]), col * 2, y + 20)
      } else {
        // Top pin is bit 7. The pins are spaced 1/72 inch apart.
        for (let pin = 0; pin < 8; pin++) {
          if (bytes[i] & (0x80 >> pin)) ctx.fillRect(col * 2, y + pin * 3, 2, 2)
        }
      }
    }
  }
}
