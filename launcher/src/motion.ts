import { renderChoices } from './ui'

const MOTION_KEY = 'moonshine.motion'

const MOTION_CHOICES: [string, string][] = [
  ['system', 'System'],
  ['off', 'Off'],
]

function readMotion(): string {
  try {
    const value = localStorage.getItem(MOTION_KEY)
    return value && MOTION_CHOICES.some(([v]) => v === value) ? value : 'system'
  } catch {
    return 'system'
  }
}

function writeMotion(value: string): void {
  try {
    localStorage.setItem(MOTION_KEY, value)
  } catch {
    // storage unavailable: the choice lasts for this session only
  }
}

/** "system" leaves it to Windows' Animation effects, which WebView2 reports as prefers-reduced-motion. */
function applyMotion(): void {
  const root = document.documentElement
  if (readMotion() === 'off') root.dataset.motion = 'off'
  else delete root.dataset.motion
}

function renderMotionControl(): string {
  return renderChoices('motion', 'motion', 'Animations', readMotion(), MOTION_CHOICES.map(([value, label]) => ({ value, label })))
}

export { applyMotion, readMotion, renderMotionControl, writeMotion }
