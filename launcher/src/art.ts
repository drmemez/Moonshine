import { invoke } from '@tauri-apps/api/core'
import { appearance } from './appearance'
import { el } from './render'
import { state } from './state'

// The game's key art from the player's own game folder, behind the Play
// page's title. Read again only when the game folder changes.
let loadedFor: string | undefined
let url = ''

async function refreshGameArt(): Promise<void> {
  const folder = state.config.paths.gameDir
  if (folder === loadedFor) return drawGameArt()
  loadedFor = folder
  let next = ''
  try {
    const bytes = await invoke<ArrayBuffer>('game_art', { config: state.config })
    if (bytes?.byteLength) next = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }))
  } catch {
    next = ''
  }
  if (loadedFor !== folder) {
    if (next) URL.revokeObjectURL(next)
    return
  }
  if (url) URL.revokeObjectURL(url)
  url = next
  drawGameArt()
}

function drawGameArt(): void {
  const hero = el('play-hero')
  if (!hero) return
  hero.hidden = !url || !appearance().bannerArt || state.tab !== 'Play'
  el('app-frame')?.classList.toggle('has-art', !hero.hidden)
  if (url && hero.dataset.art !== url) {
    hero.style.backgroundImage = `url("${url}")`
    hero.dataset.art = url
  }
}

export { drawGameArt, refreshGameArt }
