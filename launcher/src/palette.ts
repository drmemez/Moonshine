import type { BackendPresetId, PresetId, Theme, Values } from './types'

export interface ThemeTokenMeta {
  key: string
  label: string
  group: 'core' | 'detail'
}

export interface PalettePreset {
  id: PresetId
  backendPreset: BackendPresetId
  name: string
  tagline: string
  scheme: 'dark' | 'light'
  tokens: Record<string, string>
}

export const THEME_TOKENS: ThemeTokenMeta[] = [
  { key: 'bg', label: 'Base', group: 'core' },
  { key: 'surface', label: 'Surface', group: 'core' },
  { key: 'fg', label: 'Text', group: 'core' },
  { key: 'accent', label: 'Accent', group: 'core' },
  { key: 'bg-elevated', label: 'Panel', group: 'detail' },
  { key: 'surface-hover', label: 'Surface Hover', group: 'detail' },
  { key: 'border', label: 'Hairline', group: 'detail' },
  { key: 'border-strong', label: 'Strong Border', group: 'detail' },
  { key: 'fg-muted', label: 'Muted Text', group: 'detail' },
  { key: 'fg-subtle', label: 'Subtle Text', group: 'detail' },
  { key: 'accent-fg', label: 'Accent Text', group: 'detail' },
  { key: 'ok', label: 'Ready / OK', group: 'detail' },
  { key: 'warn', label: 'Caution', group: 'detail' },
  { key: 'danger', label: 'Error', group: 'detail' },
]

export const CORE_TOKEN_KEYS = ['bg', 'surface', 'fg', 'accent'] as const

export const DEFAULT_PRESET: PresetId = 'moonlight'

export const PALETTE_PRESETS: PalettePreset[] = [
  {
    id: 'moonlight',
    backendPreset: 'moonlight',
    name: 'Moonlight',
    tagline: 'Midnight blue & pale moonlight',
    scheme: 'dark',
    tokens: {
      bg: '#090b11',
      'bg-elevated': '#10131d',
      surface: '#191d28',
      'surface-hover': '#232838',
      border: '#1a1e2c',
      'border-strong': '#262c3f',
      fg: '#e8eaf2',
      'fg-muted': '#979db3',
      'fg-subtle': '#6f768e',
      accent: '#dce4ff',
      'accent-fg': '#0a0c12',
      ok: '#8fd1b0',
      warn: '#f2c879',
      danger: '#f2858a',
    },
  },
  {
    id: 'moonshine',
    backendPreset: 'moonshine',
    name: 'Moonshine',
    tagline: 'Black, bottle green & lantern yellow',
    scheme: 'dark',
    tokens: {
      bg: '#040605',
      'bg-elevated': '#08100b',
      surface: '#0f1d15',
      'surface-hover': '#16291e',
      border: '#13241a',
      'border-strong': '#2a5a3d',
      fg: '#eef2e8',
      'fg-muted': '#a3b4a7',
      'fg-subtle': '#647869',
      accent: '#f6c445',
      'accent-fg': '#161004',
      ok: '#3fc47f',
      warn: '#f0a04b',
      danger: '#ef5d5d',
    },
  },
  {
    id: 'ember',
    backendPreset: 'ember',
    name: 'Ember',
    tagline: 'Dark volcanic charcoal & orange',
    scheme: 'dark',
    tokens: {
      bg: '#0c0b0a',
      'bg-elevated': '#141210',
      surface: '#1c1917',
      'surface-hover': '#26221f',
      border: '#2a2522',
      'border-strong': '#433b35',
      fg: '#f5f2ee',
      'fg-muted': '#a89f96',
      'fg-subtle': '#736a62',
      accent: '#f97316',
      'accent-fg': '#140900',
      ok: '#4ade80',
      warn: '#fbbf24',
      danger: '#f87171',
    },
  },
  {
    id: 'obsidian',
    backendPreset: 'obsidian',
    name: 'Obsidian',
    tagline: 'Deep matte black',
    scheme: 'dark',
    tokens: {
      bg: '#0c0c0c',
      'bg-elevated': '#121212',
      surface: '#181818',
      'surface-hover': '#222222',
      border: '#262626',
      'border-strong': '#3e3e3e',
      fg: '#f2f2f2',
      'fg-muted': '#a3a3a3',
      'fg-subtle': '#6e6e6e',
      accent: '#f5f5f5',
      'accent-fg': '#0c0c0c',
      ok: '#7fa68a',
      warn: '#bfa06c',
      danger: '#bf7575',
    },
  },
  {
    id: 'vice',
    backendPreset: 'vice',
    name: 'Vice',
    tagline: 'Night purple & neon pink',
    scheme: 'dark',
    tokens: {
      bg: '#0b0710',
      'bg-elevated': '#130c1b',
      surface: '#1c1227',
      'surface-hover': '#271a35',
      border: '#21162e',
      'border-strong': '#3a2850',
      fg: '#f3ecf8',
      'fg-muted': '#ab9cbc',
      'fg-subtle': '#76688a',
      accent: '#ff4fa3',
      'accent-fg': '#1a0510',
      ok: '#5fe0b8',
      warn: '#ffc15e',
      danger: '#ff6b7a',
    },
  },
  {
    id: 'ocean',
    backendPreset: 'ocean',
    name: 'Ocean',
    tagline: 'Deep navy & sea teal',
    scheme: 'dark',
    tokens: {
      bg: '#060b10',
      'bg-elevated': '#0b131b',
      surface: '#111c27',
      'surface-hover': '#182736',
      border: '#14202c',
      'border-strong': '#23384b',
      fg: '#e6f0f6',
      'fg-muted': '#93a8b8',
      'fg-subtle': '#647a8b',
      accent: '#2ed3c6',
      'accent-fg': '#03130f',
      ok: '#6fdc9a',
      warn: '#f4c56d',
      danger: '#f2777f',
    },
  },
  {
    id: 'crimson',
    backendPreset: 'crimson',
    name: 'Crimson',
    tagline: 'Black & racing red',
    scheme: 'dark',
    tokens: {
      bg: '#0b0808',
      'bg-elevated': '#130e0e',
      surface: '#1c1515',
      'surface-hover': '#271d1d',
      border: '#251b1b',
      'border-strong': '#402b2b',
      fg: '#f6eeee',
      'fg-muted': '#b39c9c',
      'fg-subtle': '#7c6868',
      accent: '#ff4545',
      'accent-fg': '#170303',
      ok: '#69d49a',
      warn: '#f3b95a',
      danger: '#ff7a7a',
    },
  },
  {
    id: 'aurora',
    backendPreset: 'aurora',
    name: 'Aurora',
    tagline: 'Polar night & mint',
    scheme: 'dark',
    tokens: {
      bg: '#070c0c',
      'bg-elevated': '#0c1515',
      surface: '#121f1f',
      'surface-hover': '#1a2c2b',
      border: '#162424',
      'border-strong': '#26403e',
      fg: '#e9f5f2',
      'fg-muted': '#97b3ad',
      'fg-subtle': '#66807b',
      accent: '#7cf2c4',
      'accent-fg': '#04140e',
      ok: '#7cf2c4',
      warn: '#f1cf6a',
      danger: '#f2848a',
    },
  },
  {
    id: 'sunset',
    backendPreset: 'sunset',
    name: 'Sunset',
    tagline: 'Dusk plum & amber',
    scheme: 'dark',
    tokens: {
      bg: '#0e0909',
      'bg-elevated': '#160f10',
      surface: '#211617',
      'surface-hover': '#2e1f1f',
      border: '#2a1c1c',
      'border-strong': '#46302c',
      fg: '#f8efe9',
      'fg-muted': '#b9a299',
      'fg-subtle': '#836d65',
      accent: '#ffa23e',
      'accent-fg': '#1b0d00',
      ok: '#7ed69c',
      warn: '#ffd36b',
      danger: '#ff7470',
    },
  },
  {
    id: 'paper',
    backendPreset: 'paper',
    name: 'Paper',
    tagline: 'Warm editorial white',
    scheme: 'light',
    tokens: {
      bg: '#f7f6f3',
      'bg-elevated': '#fdfdfc',
      surface: '#efede8',
      'surface-hover': '#e5e2db',
      border: '#dedbd4',
      'border-strong': '#b5b0a6',
      fg: '#141413',
      'fg-muted': '#52504c',
      'fg-subtle': '#827f78',
      accent: '#141413',
      'accent-fg': '#fdfdfc',
      ok: '#3f6b4b',
      warn: '#7e5b20',
      danger: '#943d3d',
    },
  },
  {
    id: 'zinc',
    backendPreset: 'zinc',
    name: 'Zinc',
    tagline: 'Cool neutral dark',
    scheme: 'dark',
    tokens: {
      bg: '#18181b',
      'bg-elevated': '#1f1f23',
      surface: '#27272c',
      'surface-hover': '#313138',
      border: '#32323a',
      'border-strong': '#4d4d59',
      fg: '#f4f4f6',
      'fg-muted': '#a1a1aa',
      'fg-subtle': '#71717a',
      accent: '#f4f4f6',
      'accent-fg': '#18181b',
      ok: '#7ea68d',
      warn: '#c2a46e',
      danger: '#c67d81',
    },
  },
  {
    id: 'chalk',
    backendPreset: 'chalk',
    name: 'Chalk',
    tagline: 'Crisp studio gray',
    scheme: 'light',
    tokens: {
      bg: '#e6e6e4',
      'bg-elevated': '#f0f0ee',
      surface: '#dcdcd9',
      'surface-hover': '#d0d0cc',
      border: '#c4c4c0',
      'border-strong': '#92928d',
      fg: '#171717',
      'fg-muted': '#4a4a48',
      'fg-subtle': '#72726f',
      accent: '#1a1a1a',
      'accent-fg': '#f5f5f3',
      ok: '#386144',
      warn: '#755318',
      danger: '#8c3838',
    },
  },
  {
    id: 'ink',
    backendPreset: 'obsidian',
    name: 'Ink',
    tagline: 'Pure high-contrast B&W',
    scheme: 'dark',
    tokens: {
      bg: '#000000',
      'bg-elevated': '#080808',
      surface: '#111111',
      'surface-hover': '#1d1d1d',
      border: '#2c2c2c',
      'border-strong': '#686868',
      fg: '#ffffff',
      'fg-muted': '#c2c2c2',
      'fg-subtle': '#808080',
      accent: '#ffffff',
      'accent-fg': '#000000',
      ok: '#ffffff',
      warn: '#b8b8b8',
      danger: '#ffffff',
    },
  },
]

const HEX_RE = /^#[\da-f]{6}$/i

export function isValidHex(value: string): boolean {
  return HEX_RE.test(value.trim())
}

export function normalizeHex(value: string): string {
  return value.trim().toLowerCase()
}

export function getPreset(id: PresetId): PalettePreset {
  return PALETTE_PRESETS.find(preset => preset.id === id) ?? PALETTE_PRESETS[0]
}

const INK_PRESET = getPreset('ink')

function matchesPresetColors(colors: Values, preset: PalettePreset): boolean {
  return THEME_TOKENS.every(({ key }) => {
    const actual = colors[key]
    return typeof actual === 'string' && actual.toLowerCase() === preset.tokens[key].toLowerCase()
  })
}

export function detectActivePreset(theme: Theme): PresetId {
  if (theme.preset === 'obsidian' && matchesPresetColors(theme.colors, INK_PRESET)) {
    return 'ink'
  }
  const found = PALETTE_PRESETS.find(
    preset => preset.id !== 'ink' && preset.backendPreset === theme.preset,
  )
  return found ? found.id : DEFAULT_PRESET
}

export function hasCustomTokenOverrides(theme: Theme): boolean {
  const active = detectActivePreset(theme)
  if (active === 'ink') return false
  return Object.keys(theme.colors).length > 0
}

export function buildThemeForPreset(id: PresetId): Theme {
  const preset = getPreset(id)
  if (id === 'ink') {
    return {
      preset: preset.backendPreset,
      colors: { ...preset.tokens },
    }
  }
  return {
    preset: preset.backendPreset,
    colors: {},
  }
}

export function resolveEffectiveTokens(theme: Theme): Record<string, string> {
  const active = detectActivePreset(theme)
  const base = getPreset(active).tokens
  const resolved: Record<string, string> = { ...base }
  for (const { key } of THEME_TOKENS) {
    const override = theme.colors[key]
    if (override && isValidHex(override)) {
      resolved[key] = normalizeHex(override)
    }
  }
  return resolved
}

export function contrastInkForHex(hex: string): string {
  const clean = hex.replace('#', '')
  const r = Number.parseInt(clean.slice(0, 2), 16)
  const g = Number.parseInt(clean.slice(2, 4), 16)
  const b = Number.parseInt(clean.slice(4, 6), 16)
  const luminance = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
  return luminance > 0.54 ? '#0c0c0c' : '#ffffff'
}

export function applyThemeToDocument(theme: Theme): void {
  const root = document.documentElement
  const active = detectActivePreset(theme)
  root.dataset.theme = active
  const resolved = resolveEffectiveTokens(theme)
  for (const { key } of THEME_TOKENS) {
    const custom = theme.colors[key]
    if (custom && isValidHex(custom)) {
      root.style.setProperty('--' + key, normalizeHex(custom))
    } else if (active === 'ink') {
      root.style.setProperty('--' + key, resolved[key])
    } else {
      root.style.removeProperty('--' + key)
    }
  }
}

export function formatCssTokensSnippet(theme: Theme): string {
  const active = getPreset(detectActivePreset(theme))
  const resolved = resolveEffectiveTokens(theme)
  const lines = THEME_TOKENS.map(({ key }) => `  --${key}: ${resolved[key]};`)
  return `/* Moonshine — ${active.name} Palette */\n:root {\n  color-scheme: ${active.scheme};\n${lines.join('\n')}\n}\n`
}
