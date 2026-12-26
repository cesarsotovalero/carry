const MINUS = '−'

/** Millions, from cents. More digits for small amounts, and none that are only zeros. */
export function millions(cents: number): string {
  const size = Math.abs(cents / 1e8)
  const digits = size >= 99.95 ? 0 : size >= 0.995 ? 1 : 2
  const text = size.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits })
  const short = text.replace(/\.0+$/, '')
  return cents < 0 && short !== '0' ? MINUS + short : short
}

export const signed = (cents: number) => (cents > 0 && millions(cents) !== '0' ? `+${millions(cents)}` : millions(cents))

export const percent = (value: number | null, digits = 1) =>
  value === null ? '–' : `${(value * 100).toFixed(digits)}%`.replace('-', MINUS)

export const times = (value: number | null) => (value === null ? '–' : `${value.toFixed(2)}x`)

const DAY = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' })
export const day = (date: string) => DAY.format(new Date(date))

/** Days since 1970, for the axis of a chart. */
export const days = (date: string) => Date.parse(date) / 86_400_000

/** A round step for about `count` marks on an axis. */
export function step(range: number, count = 4): number {
  const rough = range / count
  const power = 10 ** Math.floor(Math.log10(rough))
  const factor = [1, 2, 2.5, 5, 10].find((factor) => factor * power >= rough) ?? 10
  return factor * power
}
