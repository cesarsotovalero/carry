/** Changes to the text of a fund. The page keeps nothing else: every field writes into this text. */

export type Section = 'investors' | 'terms' | 'waterfall' | 'events'

export interface Line {
  number: number
  text: string
  /** The name in the title of the section, for a waterfall of one investor. */
  only: string
}

/** The place of the lines of a section, without its title. */
export function lines(text: string, section: Section): Line[] {
  const found: Line[] = []
  let here = false
  let only = ''
  for (const [i, line] of text.split('\n').entries()) {
    const title = /^\s*(investors|terms|waterfall|events)\s*(for .*)?(#.*)?$/i.exec(line)
    if (title) {
      here = title[1]?.toLowerCase() === section
      only = [...line.matchAll(/"([^"]*)"/g)].map((name) => name[1]).join(', ')
    } else if (here && line.trim() && !line.trim().startsWith('#')) found.push({ number: i + 1, text: line, only })
  }
  return found
}

export function setLine(text: string, number: number, line: string) {
  return text
    .split('\n')
    .map((old, i) => (i === number - 1 ? line : old))
    .join('\n')
}

export type Part =
  | { kind: 'text'; text: string; at: number }
  | { kind: 'number'; text: string; at: number; unit: string }
  | { kind: 'date'; text: string; at: number }
  | { kind: 'comment'; text: string; at: number }

/** Splits a sentence into words that stay, and numbers and dates that can be changed. */
export function parts(line: string): Part[] {
  const found: Part[] = []
  const pattern = /("[^"]*")|(#.*$)|(\d{4}-\d\d-\d\d)|(\d[\d_]*(?:\.\d+)?)(%|bn|m|k|x)?(?=[\s,]|$)/g
  let at = 0
  const rest = (until: number) => {
    if (until > at) found.push({ kind: 'text', text: line.slice(at, until), at })
  }
  for (const match of line.matchAll(pattern)) {
    if (match[1]) continue // numbers in a name stay
    rest(match.index)
    if (match[2]) found.push({ kind: 'comment', text: match[2], at: match.index })
    else if (match[3]) found.push({ kind: 'date', text: match[3], at: match.index })
    else found.push({ kind: 'number', text: match[4] ?? '', at: match.index, unit: match[5] ?? '' })
    at = match.index + match[0].length
  }
  rest(line.length)
  return found
}

export const replace = (line: string, part: Part, text: string) =>
  line.slice(0, part.at) + text + line.slice(part.at + part.text.length)

const tidy = (value: number) => Number(value.toFixed(6))
const TARGET = /(the manager has )([\d.]+)(% of the profit)/
const managerShare = (line: string) => Number(/([\d.]+)% to the manager/.exec(line)?.[1] ?? 0)

/** The line with another part for the manager. Investors get the rest. */
function divide(line: string, manager: number) {
  const investors = tidy(100 - manager)
  const sides = [investors > 0 && `${investors}% to investors`, manager > 0 && `${manager}% to the manager`]
  return `${/^\s*/.exec(line)?.[0]}${sides.filter(Boolean).join(', ')}${/ until .*$/.exec(line)?.[0] ?? ''}`
}

/** The share of the profit is in the last line, and it is also the target of a catch-up. Both change together. */
function setShare(text: string, all: Line[], from: number, to: number) {
  return all.reduce((text, line, i) => {
    const target = Number(TARGET.exec(line.text)?.[2]) === from ? line.text.replace(TARGET, `$1${to}$3`) : line.text
    return setLine(text, line.number, i === all.length - 1 ? divide(target, to) : target)
  }, text)
}

/** Changes a number in a line of the waterfall, and what depends on it. */
export function setTier(text: string, number: number, part: Part, value: string): string {
  const waterfalls = lines(text, 'waterfall')
  const chosen = waterfalls.find((line) => line.number === number)
  const all = waterfalls.filter((line) => line.only === chosen?.only)
  const line = chosen?.text ?? ''
  const last = all.at(-1)
  const share = managerShare(last?.text ?? '')
  const side = /^% to (investors|the manager)/.exec(line.slice(part.at + part.text.length))?.[1]
  if (side) {
    const typed = Math.min(100, Number(value))
    const manager = tidy(side === 'investors' ? 100 - typed : typed)
    return number === last?.number ? setShare(text, all, share, manager) : setLine(text, number, divide(line, manager))
  }
  const isShare = line.slice(0, part.at).endsWith('the manager has ') && Number(part.text) === share
  return isShare ? setShare(text, all, share, Number(value)) : setLine(text, number, replace(line, part, value))
}

export type Basis = 'the whole fund' | 'each deal'
export const setBasis = (text: string, basis: Basis) =>
  text.replace(/^(\s*waterfall for )(the whole fund|each deal)/im, `$1${basis}`)

/** Terms that a fund can have or not, with a sentence to start from. */
export const OPTIONAL = [
  { starts: 'later investors', sentence: 'later investors pay 8% a year' },
  { starts: 'offset', sentence: 'offset 100% of fee income' },
  { starts: 'reuse', sentence: 'reuse returned cost, up to 120% of commitments' },
  { starts: 'credit line', sentence: 'credit line 500m at 5% a year, repaid after 180 days' },
  { starts: 'clawback', sentence: 'clawback, after 30% tax' },
] as const

/** Adds a sentence at the end of the terms. */
export function addTerm(text: string, sentence: string) {
  const last = lines(text, 'terms').at(-1)
  const all = text.split('\n')
  all.splice(last?.number ?? 0, 0, `  ${sentence}`)
  return all.join('\n')
}

export function removeLine(text: string, number: number) {
  const all = text.split('\n')
  all.splice(number - 1, 1)
  return all.join('\n')
}

/** The comment at the top of a file, as paragraphs. */
export function about(text: string): string[] {
  const all = text.split('\n')
  const end = all.findIndex((line) => !line.startsWith('#'))
  return all
    .slice(0, end < 0 ? undefined : end)
    .map((line) => line.replace(/^#\s?/, ''))
    .join('\n')
    .split(/\n\s*\n/)
    .map((paragraph) => paragraph.replaceAll('\n', ' ').trim())
    .filter(Boolean)
}

const QUOTE = /^\s*# "(.*)" \((.*)\)$/

/** The sentences with words of a contract in the comments above them. `carry read` writes them there. */
export function quoted(text: string) {
  const found: { sentence: string; only: string; quotes: { words: string; place: string }[] }[] = []
  let quotes: { words: string; place: string }[] = []
  let only = ''
  for (const line of text.split('\n')) {
    const [, words, place] = QUOTE.exec(line) ?? []
    if (words && place) quotes.push({ words, place })
    if (line.trim().startsWith('#')) continue
    if (/^\S/.test(line)) only = /^waterfall for "(.*)"/.exec(line)?.[1] ?? ''
    if (quotes.length > 0) found.push({ sentence: line.trim(), only, quotes })
    quotes = []
  }
  return found
}

/** The same fund without them, for a link of normal length. */
export const withoutQuotes = (text: string) => {
  const all = text.split('\n')
  return all.filter((line) => !QUOTE.test(line)).join('\n')
}
