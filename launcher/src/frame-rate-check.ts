import { recommendedGoal } from './graphics-presets'
import { t } from './i18n'
import { tuningFor } from './pc-tier'
import { settingValue } from './render'
import { state } from './state'
import type { SetupCheck } from './types'

// Left on Game, the FPS cap is the game's own, which holds 30. Once the
// hardware scan is in, the System list says what this PC holds instead.
export function recommendedCap(): string | undefined {
  if (state.hardwarePending || !state.hardware) return undefined
  return tuningFor(state.hardware, recommendedGoal()).fps
}

export function frameRateCheck(): SetupCheck | undefined {
  const fps = recommendedCap()
  if (!fps || state.config?.linux?.pins?.frame_rate) return undefined
  const cap = settingValue('frame_rate')
  const unset = cap === 'default'
  return {
    id: 'frame-rate',
    title: 'FPS cap',
    status: unset && Number(fps) > 30 ? 'warn' : 'ok',
    detail: unset ? t("The game's own cap holds 30 FPS. This PC can hold {0} FPS.", fps) : `${cap} FPS`,
    fix: unset && Number(fps) > 30 ? 'Use the recommended cap' : null,
    admin: false,
    reboot: false,
  }
}

// Keeps the check in the System list in step with the FPS cap. It joins the
// list only once the PC checks themselves have loaded.
export function syncFrameRateCheck(): void {
  const at = state.setupChecks.findIndex(check => check.id === 'frame-rate')
  const check = state.setupChecks.some(c => c.id !== 'frame-rate') ? frameRateCheck() : undefined
  if (!check) {
    if (at >= 0) state.setupChecks.splice(at, 1)
  } else if (at >= 0) {
    state.setupChecks[at] = check
  } else {
    state.setupChecks.push(check)
  }
}
