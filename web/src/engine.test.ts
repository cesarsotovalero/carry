import { readFileSync } from 'node:fs'
import { beforeAll, expect, test } from 'vitest'
import { example, report, start, workbook } from './engine'
import { millions, percent, signed, step } from './format'
import { OPTIONAL, about, addTerm, lines, parts, quoted, removeLine, replace, setBasis, setLine, setTier, withoutQuotes } from './text'

beforeAll(async () => {
  await start({ module_or_path: readFileSync(new URL('./engine/carry_bg.wasm', import.meta.url)) })
})

test('one line of EQT VIII decides when the manager is paid', () => {
  const whole = report(example('eqt-viii'))
  const each = report(setBasis(example('eqt-viii'), 'each deal'))
  expect(millions(whole.manager.carry_paid)).toBe('306')
  expect(millions(each.manager.carry_paid)).toBe('1,795')
  expect(millions(whole.manager.carry_earned)).toBe('2,717')
  expect(millions(each.manager.carry_earned)).toBe('2,717')
})

test('a mistake is explained', () => {
  expect(() => report(example('eqt-viii').replace(' buy ', ' bye '))).toThrow('line 28: expected buy, sell')
  expect(() => report(example('eqt-viii'), '2001-01-01')).toThrow('before the first closing')
})

test('the workbook is a zip file', () => {
  expect(new TextDecoder().decode(workbook(example('nordic-buyout')).slice(0, 2))).toBe('PK')
})

test('every number of the examples can be changed', () => {
  for (const name of ['eqt-viii', 'nordic-buyout']) {
    const text = example(name)
    for (const section of ['investors', 'terms', 'waterfall', 'events'] as const) {
      for (const line of lines(text, section)) {
        const all = parts(line.text)
        expect(all.map((part) => part.text + ('unit' in part ? part.unit : '')).join('')).toBe(line.text)
        for (const part of all) expect(replace(line.text, part, part.text)).toBe(line.text)
      }
    }
  }
  const [name, amount, rest] = parts('  "Fund 2" 2_400m, joins 2019-03-29')
  expect(name?.text).toBe('  "Fund 2" ')
  expect(amount).toEqual({ kind: 'number', text: '2_400', at: 11, unit: 'm' })
  expect(rest?.text).toBe(', joins ')
})

test('the lines of the waterfall change together', () => {
  const text = example('nordic-buyout')
  const waterfall = (text: string, only = '') => lines(text, 'waterfall').filter((line) => line.only === only)
  const all = waterfall(text)
  const change = (row: number, field: number, value: string) => {
    const line = all.at(row)
    const part = parts(line?.text ?? '').filter((part) => part.kind === 'number')[field]
    if (!line || !part) throw new Error('no such number')
    const changed = setTier(text, line.number, part, value)
    report(changed)
    expect(waterfall(changed, 'Life Insurance Company')).toEqual(waterfall(text, 'Life Insurance Company'))
    return waterfall(changed).map((line) => line.text.trim())
  }
  const quarter = ['100% to the manager until the manager has 25% of the profit', '75% to investors, 25% to the manager']
  expect(change(3, 1, '25').slice(2)).toEqual(quarter)
  expect(change(3, 0, '75').slice(2)).toEqual(quarter)
  expect(change(2, 1, '25').slice(2)).toEqual(quarter)
  expect(change(2, 0, '60')[2]).toBe('40% to investors, 60% to the manager until the manager has 20% of the profit')
  expect(change(1, 1, '6')[1]).toBe('100% to investors until investors earn 6% a year')
})

test('an investor with own terms keeps them', () => {
  const text = example('nordic-buyout')
  const own = lines(text, 'waterfall').filter((line) => line.only)
  expect(own.map((line) => line.only)).toEqual(Array(3).fill('Life Insurance Company'))
  const last = own.at(-1)
  const part = parts(last?.text ?? '').find((part) => part.kind === 'number')
  if (!last || !part) throw new Error('no such line')
  // With the same terms as the others but the catch-up, the manager gets more from this investor.
  const changed = setTier(text, last.number, part, '80')
  expect(lines(changed, 'waterfall').at(-1)?.text.trim()).toBe('80% to investors, 20% to the manager')
  expect(lines(changed, 'waterfall').slice(0, 4)).toEqual(lines(text, 'waterfall').slice(0, 4))
  const worth = (text: string) => report(text).investors.map((investor) => investor.own_terms)
  const [before, now] = [worth(text), worth(changed)]
  expect(before.map((own) => own !== null)).toEqual([true, true, false, false])
  expect(now[1]).toBeLessThan(before[1] ?? 0)
  // The name of the investor stays when the waterfall changes to each deal.
  expect(report(setBasis(text, 'each deal')).whole_fund).toBe(false)
  expect(lines(setBasis(text, 'each deal'), 'waterfall').at(-1)?.only).toBe('Life Insurance Company')
})

test('every optional term can be put in and taken out', () => {
  for (const { sentence, starts } of OPTIONAL) {
    const without = lines(example('eqt-viii'), 'terms')
      .filter((line) => line.text.trim().startsWith(starts))
      .reduce((text, line) => removeLine(text, line.number), example('eqt-viii'))
    const text = addTerm(without, sentence)
    expect(lines(text, 'terms').at(-1)?.text.trim()).toBe(sentence)
    report(text)
    expect(removeLine(text, lines(text, 'terms').at(-1)?.number ?? 0)).toBe(without)
  }
  expect(setLine('a\nb', 2, 'c')).toBe('a\nc')
})

test('the words of the contract belong to their sentences', () => {
  const text = example('nordic-buyout')
  const all = quoted(text)
  const fee = all.find((line) => line.sentence.startsWith('fee'))
  expect(fee?.quotes).toHaveLength(3)
  expect(fee?.quotes[0]?.words).toContain('one and three-quarters (1.75) per cent. per annum of the total Commitments')
  expect(fee?.quotes[0]?.place).toBe('page 3')
  expect(all.at(-1)).toMatchObject({ sentence: '85% to investors, 15% to the manager', only: 'Life Insurance Company' })
  expect(quoted(withoutQuotes(text))).toEqual([])
  expect(report(withoutQuotes(text)).manager).toEqual(report(text).manager)
  expect(quoted(example('eqt-viii'))).toEqual([])
})

test('the comment at the top describes the fund', () => {
  expect(about(example('eqt-viii'))).toHaveLength(3)
  expect(about('fund "A" in SEK\n# no')).toEqual([])
})

test('numbers read well', () => {
  expect(millions(-1_234_567_89)).toBe('−1.2')
  expect(millions(30_610_000_000)).toBe('306')
  expect(millions(4_950_000_000)).toBe('49.5')
  expect(millions(12_000_000)).toBe('0.12')
  expect(millions(1000)).toBe('0')
  expect(signed(5e8)).toBe('+5')
  expect(percent(-0.0123)).toBe('−1.2%')
  expect(percent(null)).toBe('–')
  expect(step(2900)).toBe(1000)
})
