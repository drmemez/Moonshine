import type { DiagnosticLogLine } from '../api/diagnostics'
import type { LogFilter } from '../types'

export const MAX_LOG_LINES = 8000

export interface StoredLogLine extends DiagnosticLogLine {
  timestamp: string
  index: number
}

function problem(line: DiagnosticLogLine): boolean {
  return line.level === 'warn' || line.level === 'error'
}

// Count the retained history independently of the current search. Absolute
// indices let a filtered view evict rows even when no new lines match.
export class LogBuffer {
  readonly lines: StoredLogLine[] = []
  readonly counts: Record<LogFilter, number> = { all: 0, game: 0, shaders: 0, launcher: 0, problems: 0 }
  nextIndex = 0

  private count(line: DiagnosticLogLine, delta: number): void {
    this.counts.all += delta
    this.counts[line.category] += delta
    if (problem(line)) this.counts.problems += delta
  }

  append(batch: DiagnosticLogLine[], timestamp: string): void {
    const excess = Math.max(0, this.lines.length + batch.length - MAX_LOG_LINES)
    for (const line of this.lines.splice(0, excess)) this.count(line, -1)

    // A burst larger than the entire history only needs its final window.
    const skip = Math.max(0, batch.length - MAX_LOG_LINES)
    this.nextIndex += skip
    for (let i = skip; i < batch.length; i++) {
      const line = batch[i]
      this.lines.push({ ...line, timestamp, index: this.nextIndex++ })
      this.count(line, 1)
    }
  }
}

// The runtime's tracing lines: UTC time (the row shows its own), level (the
// row's marker shows it), module, message, then key=value fields.
const TRACE = /^\d{4}-\d\d-\d\dT[\d:.]+Z\s+(?:TRACE|DEBUG|INFO|WARN|ERROR)\s+([\w:]+):\s(.*)$/s

export interface ReadableLog {
  module?: string
  message: string
  fields?: string
}

export function readableLog(text: string): ReadableLog {
  const trace = TRACE.exec(text)
  if (!trace) return { message: text }
  const path = trace[1].replace(/^larp_/, '').split('::')
  const module = path.length > 2 ? `${path[0]}::${path[path.length - 1]}` : path.join('::')
  const body = trace[2]
  const at = body.search(/\s[A-Za-z_][\w.]*=/)
  if (at < 0) return { module, message: body }
  return { module, message: body.slice(0, at), fields: body.slice(at + 1).trim() }
}

// Shader preparation prints a step every few dozen programs; its drawer and
// the taskbar show that progress, so Logs keeps only the finished count.
export function progressStep(text: string): boolean {
  const step = /^PROGRESS (\d+)\/(\d+)/.exec(text)
  return !!step && step[1] !== step[2]
}

export function logSearch(query: string): RegExp | undefined {
  // Treat paths, brackets and other punctuation literally. Use the same
  // Unicode-aware comparison for filtering and highlighting.
  return query ? new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'iu') : undefined
}

export function matchesLog(line: StoredLogLine, filter: LogFilter, search?: RegExp): boolean {
  const included = filter === 'problems' ? problem(line) : filter === 'all' || filter === line.category
  return included && (!search || search.test(line.text))
}
