// U26's upper-case bank has 8 × 10 key positions, each with four modifier states.
// The two mode keys use Page Up / Page Down on a modern keyboard.
const matrix = [
  'Digit0', 'Digit8', 'Quote',     'KeyC', 'KeyK', 'KeyS', '',         'F4',     'Space',      '',
  'Digit1', 'Digit9', 'Backquote', 'KeyD', 'KeyL', 'KeyT', '',         'F5',     '',           '',
  'Digit2', 'Minus',  'Comma',     'KeyE', 'KeyM', 'KeyU', 'PageUp',   'Escape', '',           '',
  'Digit3', 'Equal',  'Period',    'KeyF', 'KeyN', 'KeyV', '',         'Tab',    '',           '',
  'Digit4', 'Backslash', 'Slash',  'KeyG', 'KeyO', 'KeyW', 'PageDown', 'F6',     'ArrowLeft',  '',
  'Digit5', 'BracketLeft', 'F7',   'KeyH', 'KeyP', 'KeyX', 'F1',       '',       'ArrowUp',    '',
  'Digit6', 'BracketRight', 'KeyA','KeyI', 'KeyQ', 'KeyY', 'F2',       '',       'ArrowDown',  '',
  'Digit7', 'Semicolon', 'KeyB',   'KeyJ', 'KeyR', 'KeyZ', 'F3',       'Enter',  'ArrowRight', '',
]

export const panelKeys = [
  ['PageUp', '中文'], ['PageDown', '西文'], ['F1', 'F1'], ['F2', 'F2'], ['F3', 'F3'],
]

export function keyAddress(code: string, shift = false, ctrl = false) {
  if (code === 'Backspace') code = 'ArrowLeft'
  if (code === 'NumpadEnter') code = 'Enter'
  const position = code ? matrix.indexOf(code) : -1
  return position < 0 ? undefined : (position * 4) + Number(shift) + Number(ctrl) * 2
}
