import type { SessionReport } from './types'

// Caps the session card may offer. 40 judders on a 60 Hz screen without
// VRR; under 30 a lighter preset does more than a lower cap.
const choices = [240, 165, 144, 120, 90, 60, 30]

// Common refresh rates. A median within 2% of one may be the screen's
// pace, not the PC's, as when the driver forces VSync on.
const refreshRates = [60, 75, 100, 120, 144, 165, 240]

/** A lower FPS cap this PC holds, when the last session showed the set one
 *  out of its reach: the median frame of play came at under nine tenths of
 *  the cap's rate. The median, so a run of long frames cannot pull it down,
 *  and only frames of play, so menus and time away do not count. The offer
 *  leaves a tenth of headroom under that median. Not "the cap set the pace":
 *  Reflex waits count there, and it waits most when the card cannot keep up.
 *  None when the screen may have set the pace (`screenPaced`: VSync on, or
 *  tearing off, which holds a borderless window to the refresh rate): a PC
 *  held to 60 by a 60 Hz screen would be offered 30 for nothing. */
export function steadyCap(report: SessionReport, cap: number, screenPaced = false): { typical: number; cap: number } | undefined {
  if (screenPaced || !report.playKnown || report.seconds < 180 || !(cap > 30) || !(report.medianMs > 0)) return undefined
  const typical = 1000 / report.medianMs
  if (typical >= cap * 0.9 || refreshRates.some(rate => Math.abs(typical - rate) <= rate * 0.02)) return undefined
  const offer = choices.find(choice => choice < cap && choice <= typical * 0.9)
  return offer ? { typical, cap: offer } : undefined
}
