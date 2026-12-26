import init, * as wasm from './engine/carry'

/** Amounts are in cents, rates are fractions, dates are texts such as 2026-12-31. */
export interface Measures {
  irr: number | null
  tvpi: number | null
  dpi: number | null
  rvpi: number | null
}

export interface Side extends Measures {
  name: string
  pays_fee: boolean
  commitment: number
  paid_in: number
  received: number
  value: number
  /** What the investor's own terms are worth, compared with the terms of the others. */
  own_terms: number | null
}

export interface Holding {
  name: string
  cost: number
  cost_left: number
  received: number
  value: number
  multiple: number | null
  irr: number | null
}

export interface Payment {
  date: string
  company: string
  amount: number
  free: number
  /** One for each line of all waterfalls, in the order of the text. */
  steps: { investors: number; manager: number }[]
}

export type What =
  | { call: 'fee' | 'expense' | 'interest' | { purchase: number } }
  | 'equalisation'
  | 'late_interest'
  | { distribution: number }
  | 'clawback'

export interface Report {
  name: string
  currency: string
  first_closing: string
  date: string
  whole_fund: boolean
  ended: boolean
  tiers: { line: number; text: string; only_for: string[] }[]
  fee_payers: Side
  without_credit_line: Measures | null
  index: { ks_pme: number; direct_alpha: number | null } | null
  investors: Side[]
  manager: { fees: number; carry_paid: number; carry_earned: number }
  portfolio: Holding
  deals: Holding[]
  payments: Payment[]
  entries: { date: string; used: string; what: What; investors: number[]; manager: number }[]
  history: {
    date: string
    paid_in: number
    received: number
    value: number
    carry_paid: number
    carry_earned: number
  }[]
  exits: { part: number; price: number; investors: number; manager: number; clawback: number; irr: number | null }[]
}

export const start = init
export const example = (name: string): string => wasm.example(name) ?? ''
/** Throws an error with a message for the reader when the text has a mistake. */
export const report = (text: string, date?: string): Report => JSON.parse(wasm.report(text, date))
export const workbook = (text: string, date?: string) => wasm.workbook(text, date)
