import { currentTuning, pcTunings, pickedTuning, recommendedGoal } from '../graphics-presets'
import { t } from '../i18n'
import { optimizerActive } from '../optimizer'
import { compactGpuName, isNvidiaGpu, tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import type { Goal } from '../pc-tier'

// What each goal is for, in the player's words. The settings line under it
// comes from the scan, so it says what this PC actually gets.
const modeHelp: Record<Goal, { title: string; help: string }> = {
  performance: {
    title: 'Max FPS',
    help: 'The highest frame rate this PC can hold. Detail comes down where it costs the most frames.',
  },
  balanced: {
    title: 'Balanced',
    help: 'A steady frame rate with good detail. The right pick for most players.',
  },
  quality: {
    title: 'Max graphics',
    help: 'The most detail this PC can show, held at a steady frame rate.',
  },
  quiet: {
    title: 'Quiet',
    help: 'Lighter settings and a lower cap, so the graphics card works less and the fans stay down. Menus run at 60 FPS.',
  },
  competitive: {
    title: 'Low input lag',
    help: 'The quickest response to your mouse and controller: low detail, the highest cap and the shortest frame queue.',
  },
  cinematic: {
    title: 'Cinematic',
    help: 'The film look: full detail with motion blur and depth of field on.',
  },
  battery: {
    title: 'Battery',
    help: 'For a laptop off its charger: the lightest settings and a low cap to save charge.',
  },
}

function goalExtras(goal: Goal): string[] {
  const nvidia = isNvidiaGpu()
  if (goal === 'competitive') return [nvidia ? t('Reflex Boost') : t('One-frame queue')]
  if (goal === 'cinematic') return [t('Motion blur and depth of field on')]
  if (goal === 'quiet' || goal === 'battery') return [t('Menus at 60 FPS')]
  return [nvidia ? t('Reflex on') : t('{0}: {1}', t('Frame queue limit'), t('2 frames'))]
}

export function modeTitle(goal: string): string {
  return modeHelp[goal as Goal]?.title ?? goal
}

export function hardwareLine(): string {
  const hw = state.hardware
  if (state.hardwarePending) return t('Detecting…')
  const facts = [compactGpuName(hw?.gpu)]
  if (hw?.vramBytes) facts.push(t('{0} GB', String(Math.round(hw.vramBytes / 2 ** 30))))
  if (hw?.logicalCores) facts.push(t('{0} threads', String(hw.logicalCores)))
  return facts.filter(Boolean).join(' · ')
}

/** The performance modes as cards: what each is for, what it sets here, and which fits this PC. */
export function renderModeCards(opts: { setup?: boolean } = {}): string {
  if (state.hardwarePending) {
    return `<p class="mode-pending" role="status">${tx('Reading your hardware…')}</p>`
  }
  const tunings = pcTunings()
  const recommended = recommendedGoal()
  const active = optimizerActive() ? undefined : currentTuning()?.goal
  const custom = !active && pickedTuning() === 'custom'
  const cards = tunings.map(item => {
    const info = modeHelp[item.goal]
    const on = item.goal === active
    const pick = item.goal === recommended
    const sets = [t('{0} detail', t(item.preset.label)), t('{0} FPS cap', item.fps), ...goalExtras(item.goal)]
    return `<button type="button" class="mode-card${on ? ' on' : ''}" data-action="pc-tuning" data-goal="${item.goal}"
        aria-pressed="${on}" id="mode-${item.goal}">
      <span class="mode-top">
        <strong>${tx(info.title)}</strong>
        ${pick ? `<span class="mode-badge">${tx('Best for this PC')}</span>` : ''}
        ${on ? `<span class="mode-badge on">${tx('Active')}</span>` : ''}
      </span>
      <span class="mode-help">${tx(info.help)}</span>
      <span class="mode-sets">${sets.map(s => `<span>${esc(s)}</span>`).join('')}</span>
    </button>`
  }).join('')
  const own = opts.setup ? `<button type="button" class="mode-card${custom ? ' on' : ''}" data-action="pc-tuning" data-goal="custom" aria-pressed="${custom}" id="mode-custom">
      <span class="mode-top"><strong>${tx('Custom')}</strong>${custom ? `<span class="mode-badge on">${tx('Active')}</span>` : ''}</span>
      <span class="mode-help">${tx('Keep the settings as they are and set everything yourself under Settings.')}</span>
    </button>` : ''
  const status = active ? t('Now: {0}', t(modeHelp[active].title))
    : optimizerActive() ? t('Now: the optimizer is tuning')
    : t('Now: your own settings')
  return `<div class="mode-picker">
    <div class="mode-head">
      <div class="mode-hw">${opts.setup ? '' : `<small>${esc(hardwareLine())}</small>`}<small>${esc(status)}</small></div>
      ${active === recommended ? '' : `<button type="button" class="btn sm primary" data-action="pc-tuning" data-goal="${recommended}">${tx('Apply recommended ({0})', t(modeHelp[recommended].title))}</button>`}
    </div>
    <div class="mode-grid" role="group" aria-label="${tx('Performance mode')}">${cards}${own}</div>
    <p class="mode-note">${tx('A mode sets the detail preset, upscaling and FPS cap together. Change any single setting afterwards and the mode shows as your own settings; nothing else is touched.')}</p>
  </div>`
}
