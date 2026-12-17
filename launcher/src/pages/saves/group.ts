import { esc } from '../../ui'

// Which groups the player folded or unfolded; the page re-renders often and must keep them.
const chosen = new Map<string, boolean>()

export interface GroupOptions {
  /** Shown beside the title, such as a count. */
  tag?: string
  /** Folded until the player opens it. */
  closed?: boolean
  headingId?: string
}

/** A titled section of the Saves page that folds away. */
export function group(id: string, title: string, detail: string, body: string, opts: GroupOptions = {}): string {
  const open = chosen.get(id) ?? !opts.closed
  const heading = opts.headingId ? ` id="${esc(opts.headingId)}" tabindex="-1"` : ''
  return `<details class="sv-group" data-group="${esc(id)}"${open ? ' open' : ''}>
    <summary class="sv-group-head">
      <span class="sv-group-chev" aria-hidden="true"></span>
      <span class="sv-group-text">
        <h3 class="sv-group-title"${heading}>${title}</h3>
        ${detail ? `<span class="sv-group-detail">${detail}</span>` : ''}
      </span>
      ${opts.tag ? `<span class="runtime-tag">${opts.tag}</span>` : ''}
    </summary>
    <div class="sv-group-body">${body}</div>
  </details>`
}

/** Unfolds a group before something inside it is scrolled to or focused. */
export function openGroup(id: string): void {
  chosen.set(id, true)
  const node = document.querySelector<HTMLDetailsElement>(`details[data-group="${CSS.escape(id)}"]`)
  if (node) node.open = true
}

document.addEventListener('toggle', event => {
  const node = event.target
  if (node instanceof HTMLDetailsElement && node.dataset.group) chosen.set(node.dataset.group, node.open)
}, true)
