import type { DiagnosticStatus } from './api/diagnostics'
import { t } from './i18n'

// How the last play sessions ended, newest last. Kept in the WebView's own
// storage like the Optimizer's state: losing it only resets the count.
const outcomesKey = 'moonshine.session-outcomes'
const keptOutcomes = 20

type Outcome = { endedMs: number; crashed: boolean }

function sessionOutcomes(): Outcome[] {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(outcomesKey) ?? '[]')
    return Array.isArray(list)
      ? list.filter((item): item is Outcome => typeof item?.endedMs === 'number' && typeof item?.crashed === 'boolean')
      : []
  } catch {
    return []
  }
}

// Called once per exit of a play session that was running. A start that
// failed before the game ran is not a session.
function noteSessionEnd(status: DiagnosticStatus): void {
  if (status.kind !== 'play' || status.active || status.startupError) return
  const list = [...sessionOutcomes(), { endedMs: Date.now(), crashed: !!status.crash }].slice(-keptOutcomes)
  try { localStorage.setItem(outcomesKey, JSON.stringify(list)) } catch { /* session only */ }
}

// Empty until a session ends with this build: no count is better than a made-up one.
function crashFreeSummary(): string {
  const list = sessionOutcomes()
  if (!list.length) return ''
  return t('{0} of {1} sessions', String(list.filter(item => !item.crashed).length), String(list.length))
}

export { crashFreeSummary, noteSessionEnd }
