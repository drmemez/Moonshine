import { held, nearest, Repeat, type Command, type Direction } from './padinput'
import { t } from './i18n'
import { state } from './state'
import { renderChoices } from './ui'

// A controller moves through the launcher the way the keyboard does: the d-pad
// or left stick moves focus, A presses, B backs out, the bumpers switch views
// and the triggers switch Settings sections. The pad is read only while this
// window has focus, so a game in front of it never makes the launcher react.

const SCROLL_STICK = 0.25
const POLL_MS = 16
const SCROLL_PX = 18

const PAD_NAV_KEY = 'moonshine.padNav'
const PAD_NAV_CHOICES: [string, string][] = [
  ['on', 'On'],
  ['off', 'Off'],
]

let enabled = readPadNav() === 'on'

function readPadNav(): string {
  try {
    const value = localStorage.getItem(PAD_NAV_KEY)
    return value && PAD_NAV_CHOICES.some(([v]) => v === value) ? value : 'on'
  } catch {
    return 'on'
  }
}

function writePadNav(value: string): void {
  try {
    localStorage.setItem(PAD_NAV_KEY, value)
  } catch {
    // storage unavailable: the choice lasts for this session only
  }
  enabled = value === 'on'
  if (enabled) wake()
  else document.documentElement.classList.remove('pad-nav')
  drawLegend()
}

function renderPadNavControl(): string {
  return renderChoices('pad-nav', 'padNav', 'Controller navigation', readPadNav(), PAD_NAV_CHOICES.map(([value, label]) => ({ value, label })))
}

const FOCUSABLE = 'button, a[href], input:not([type="hidden"]), select, textarea, summary, [tabindex]'

/** Where focus may go: the top open dialog, an open menu, the palette drawer, or the page. */
function scope(): HTMLElement | Document {
  const dialogs = document.querySelectorAll<HTMLDialogElement>('dialog[open]')
  if (dialogs.length) return dialogs[dialogs.length - 1]
  const menu = [...document.querySelectorAll<HTMLElement>('[popover]')].find(el => el.matches(':popover-open'))
  if (menu) return menu
  return document.querySelector<HTMLElement>('.palette-drawer.open') ?? document
}

function targets(root: HTMLElement | Document): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(el =>
    el.tabIndex >= 0 &&
    !(el as HTMLButtonElement).disabled &&
    !el.closest('[inert]') &&
    el.checkVisibility({ checkVisibilityCSS: true }) &&
    el.getClientRects().length > 0)
}

let lastId = ''

function current(root: HTMLElement | Document): HTMLElement | null {
  const active = document.activeElement
  if (active instanceof HTMLElement && active !== document.body && root.contains(active)) return active
  // A saved setting redraws its row, and focus waits on the page until the
  // new control takes it back by id. A press or a held direction in between
  // belongs to that control, not to wherever the page would send it.
  const redrawn = lastId ? document.getElementById(lastId) : null
  if (active === document.body && redrawn && root.contains(redrawn) && targets(redrawn.parentElement ?? root).includes(redrawn)) {
    redrawn.focus({ preventScroll: true })
    return redrawn
  }
  return null
}

function show(el: HTMLElement): void {
  el.focus({ preventScroll: true })
  el.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}

/** Sends a key to the launcher's own handlers; true when one of them used it. */
function key(target: EventTarget, name: string): boolean {
  const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true })
  target.dispatchEvent(event)
  return event.defaultPrevented
}

const ARROWS: Record<Direction, string> = { up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft', right: 'ArrowRight' }

/** The next enabled option that way. Left and right stop at the ends, as a closed list's arrow keys do; A goes round. */
function step(select: HTMLSelectElement, by: number, round = false): void {
  const options = [...select.options]
  const at = (i: number) => round ? (i + options.length) % options.length : i
  let index = at(select.selectedIndex + by)
  for (let tries = 1; tries < options.length && index >= 0 && index < options.length && options[index].disabled; tries++) index = at(index + by)
  if (index < 0 || index >= options.length || index === select.selectedIndex || options[index].disabled) return
  select.selectedIndex = index
  select.dispatchEvent(new Event('input', { bubbles: true }))
  select.dispatchEvent(new Event('change', { bubbles: true }))
}

/** Controls that use left and right themselves: choice groups, tab lists, sliders and lists. */
function within(el: HTMLElement, direction: Direction): boolean {
  const horizontal = direction === 'left' || direction === 'right'
  const forward = direction === 'right' || direction === 'down'
  const group = el.closest('[role="tablist"], [role="radiogroup"]')
  if (group && el instanceof HTMLButtonElement) {
    const vertical = group.getAttribute('aria-orientation') === 'vertical'
    if (vertical !== horizontal) return key(el, ARROWS[direction])
  }
  if (!horizontal) return false
  if (el instanceof HTMLInputElement && el.type === 'range' && !el.disabled) {
    if (forward) el.stepUp()
    else el.stepDown()
    el.dispatchEvent(new Event('input', { bubbles: true }))
    el.dispatchEvent(new Event('change', { bubbles: true }))
    return true
  }
  if (el instanceof HTMLSelectElement && !el.disabled) {
    step(el, forward ? 1 : -1)
    return true
  }
  if (el instanceof HTMLInputElement && el.type === 'number' && !el.disabled && !el.readOnly) {
    nudge(el, forward ? 1 : -1)
    return true
  }
  return false
}

// A held direction repeats, so a number climbs a twentieth of its range a
// step: from nothing to the most the field allows in about two seconds.
function nudge(input: HTMLInputElement, by: number): void {
  const min = input.min === '' ? 0 : Number(input.min)
  const max = input.max === '' ? NaN : Number(input.max)
  const value = input.value === '' ? min : Number(input.value)
  const step = Number.isFinite(max) && max > min ? Math.max(1, Math.round((max - min) / 20)) : Math.max(1, Number(input.step) || 1)
  let next = value + by * step
  if (Number.isFinite(max)) next = Math.min(max, next)
  next = Math.max(min, next)
  if (next === value) return
  input.value = String(next)
  input.dispatchEvent(new Event('input', { bubbles: true }))
  input.dispatchEvent(new Event('change', { bubbles: true }))
}

function move(direction: Direction): void {
  const root = scope()
  const from = current(root)
  if (!from) {
    const selected = root === document ? document.querySelector<HTMLElement>('.rail-nav [aria-selected="true"]') : null
    const first = selected ?? root.querySelector<HTMLElement>('[autofocus]') ?? targets(root)[0]
    if (first) show(first)
    return
  }
  if (within(from, direction)) return
  const list = targets(root).filter(el => el !== from)
  const index = nearest(from.getBoundingClientRect(), list.map(el => el.getBoundingClientRect()), direction)
  if (index >= 0) show(list[index])
}

function press(): void {
  const el = current(scope())
  if (!el) return move('down')
  if (el instanceof HTMLSelectElement) return step(el, 1, true)
  // Typing needs a keyboard; A leaves the caret where it is. Number fields
  // take left and right instead.
  if (el instanceof HTMLInputElement && !['checkbox', 'radio', 'button', 'submit', 'range'].includes(el.type)) return
  if (el instanceof HTMLTextAreaElement) return
  el.click()
}

function back(): void {
  const dialogs = document.querySelectorAll<HTMLDialogElement>('dialog[open]')
  const dialog = dialogs[dialogs.length - 1]
  if (dialog) {
    // As Escape does: the dialog may refuse, as the update dialog does while installing.
    if (dialog.dispatchEvent(new Event('cancel', { cancelable: true }))) dialog.close()
    return
  }
  const menu = [...document.querySelectorAll<HTMLElement>('[popover]')].find(el => el.matches(':popover-open'))
  if (menu) {
    menu.hidePopover()
    document.querySelector<HTMLElement>(`[popovertarget="${menu.id}"], [aria-controls="${menu.id}"]`)?.focus({ preventScroll: true })
    return
  }
  // Escape closes the palette drawer and clears the settings search.
  if (key(document.activeElement ?? document.body, 'Escape')) return
  if (document.activeElement?.closest('.canvas')) {
    const tab = document.querySelector<HTMLElement>('.rail-nav [aria-selected="true"]')
    if (tab) show(tab)
  }
}

function cycle(selector: string, by: number): void {
  if (scope() !== document) return
  const tabs = [...document.querySelectorAll<HTMLButtonElement>(selector)].filter(tab => !tab.disabled && tab.getClientRects().length)
  if (!tabs.length) return
  const at = tabs.findIndex(tab => tab.getAttribute('aria-selected') === 'true')
  const next = tabs[(at + by + tabs.length) % tabs.length]
  next.click()
  show(next)
}

function run(command: Command): void {
  if (state.updateInstalling) return
  if (state.capturingBind) {
    // A key is being bound; only B, which cancels it as Escape does, may reach it.
    if (command === 'back') key(document.activeElement ?? document.body, 'Escape')
    return
  }
  document.documentElement.classList.add('pad-nav')
  switch (command) {
    case 'press': return press()
    case 'back': return back()
    case 'prevView': return cycle('.rail-nav [role="tab"]', -1)
    case 'nextView': return cycle('.rail-nav [role="tab"]', 1)
    case 'prevSection': return cycle(sectionTabs(), -1)
    case 'nextSection': return cycle(sectionTabs(), 1)
    case 'play': {
      const launch = document.getElementById('topbar-launch') as HTMLButtonElement | null
      if (scope() === document && launch && !launch.disabled) launch.click()
      return
    }
    case 'help': return toggleLegend()
    default: return move(command)
  }
}

// The page's own sections: Settings categories, or the save editor's.
function sectionTabs(): string {
  if (state.tab === 'Settings') return '.settings-sections [role="tab"]'
  if (document.querySelector('.se-nav')) return '.se-nav [role="tab"]'
  return '.no-sections'
}

// What each button does, shown while a controller is in use. Y hides or shows it.
let legendHidden = false
function toggleLegend(): void {
  legendHidden = !legendHidden
  drawLegend()
}

function drawLegend(): void {
  let bar = document.getElementById('pad-legend')
  const show = enabled && document.documentElement.classList.contains('pad-nav') && !legendHidden
  if (!show) {
    bar?.remove()
    return
  }
  if (!bar) {
    bar = document.createElement('div')
    bar.id = 'pad-legend'
    bar.className = 'pad-legend'
    bar.setAttribute('aria-hidden', 'true')
    document.body.append(bar)
  }
  const sections = sectionTabs() !== '.no-sections'
  const items: [string, string][] = [
    ['A', t('Select')], ['B', t('Back')], ['LB RB', t('Pages')],
    ...(sections ? [['LT RT', t('Sections')] as [string, string]] : []),
    ['☰', t('Play')], ['Y', t('Hide help')],
  ]
  const html = items.map(([button, label]) => `<span><kbd>${button}</kbd>${label}</span>`).join('')
  if (bar.innerHTML !== html) bar.innerHTML = html
}

function remember(): void {
  const active = document.activeElement
  if (active instanceof HTMLElement && active !== document.body) lastId = active.id
}

function scrollBy(amount: number): void {
  const from = document.activeElement?.closest<HTMLElement>('.console-output, .settings-content, .settings-sections, .canvas, .palette-drawer')
  const scroller = from ?? document.querySelector<HTMLElement>('.canvas')
  scroller?.scrollBy({ top: amount * SCROLL_PX })
}

const repeat = new Repeat()
let timer = 0
let primed = false

function listening(): boolean {
  return enabled && document.visibilityState === 'visible' && document.hasFocus()
}

function pads(): Gamepad[] {
  return [...navigator.getGamepads()].filter((pad): pad is Gamepad => !!pad?.connected && pad.mapping === 'standard')
}

function poll(): void {
  timer = 0
  const list = listening() ? pads() : []
  if (!list.length) {
    primed = false
    return
  }
  const down = new Set<Command>()
  let scroll = 0
  for (const pad of list) {
    for (const command of held(pad)) down.add(command)
    const y = pad.axes[3] ?? 0
    if (Math.abs(y) > SCROLL_STICK) scroll += y
  }
  if (!primed) {
    repeat.prime(down)
    primed = true
  } else {
    for (const command of repeat.fire(performance.now(), down)) {
      run(command)
      remember()
      drawLegend()
    }
    if (scroll && scope() === document) scrollBy(scroll)
  }
  timer = window.setTimeout(poll, POLL_MS)
}

function wake(): void {
  if (!timer && listening()) timer = window.setTimeout(poll, 0)
}

function startPadNavigation(): void {
  window.addEventListener('gamepadconnected', wake)
  window.addEventListener('focus', wake)
  document.addEventListener('visibilitychange', wake)
  // The mouse or keyboard takes over again: their own focus rules apply.
  for (const type of ['pointermove', 'pointerdown', 'keydown'] as const) {
    window.addEventListener(type, event => {
      if (event.isTrusted && document.documentElement.classList.contains('pad-nav')) {
        document.documentElement.classList.remove('pad-nav')
        drawLegend()
      }
    }, { capture: true, passive: true })
  }
  wake()
}

export { readPadNav, renderPadNavControl, startPadNavigation, writePadNav }
