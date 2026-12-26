import { type CSSProperties, useState } from 'react'
import { type Part, parts } from './text'

/** One line of the fund. Its numbers and dates are fields. */
export function Sentence({ line, onChange }: { line: string; onChange: (part: Part, value: string) => void }) {
  const all = parts(line.trimStart())
  const indent = line.length - line.trimStart().length
  const name = all.map((part) => part.text + ('unit' in part ? part.unit : '')).join('')
  return (
    <span className="sentence">
      {all.map((part, i) => {
        const place = { ...part, at: part.at + indent }
        if (part.kind === 'text') return part.text
        if (part.kind === 'comment') return <small key={i}>{part.text}</small>
        const field = { label: `Number ${i} in: ${name}`, value: part.text, onChange: (value: string) => onChange(place, value) }
        return part.kind === 'date' ? <DateField key={i} {...field} /> : <NumberField key={i} {...field} unit={part.unit} />
      })}
    </span>
  )
}

interface Field {
  label: string
  value: string
  onChange: (value: string) => void
}

const width = (text: string) => ({ '--length': `${text.length + 0.6}ch` }) as CSSProperties

export function NumberField({ label, value, onChange, unit }: Field & { unit: string }) {
  // What is being typed, such as nothing at all, until the field is left.
  const [typed, setTyped] = useState<string | null>(null)
  const plain = value.replaceAll('_', '')
  const shown = typed ?? plain
  const size = Number(plain)
  const step = unit === '%' ? (size < 4 ? 0.25 : 1) : unit === 'x' ? 0.1 : unit && size >= 50 ? 10 : 1
  return (
    <span className="number">
      <input
        type="number"
        aria-label={label}
        min={0}
        step={step}
        value={shown}
        style={width(shown)}
        onChange={(event) => {
          const text = event.target.value
          setTyped(text)
          if (/^\d+(\.\d+)?$/.test(text)) onChange(text.replace(/\B(?=(\d{3})+(?!\d))(?<!\.\d*)/g, '_'))
        }}
        onBlur={() => setTyped(null)}
      />
      {unit}
    </span>
  )
}

export function DateField({ label, value, onChange }: Field) {
  const [typed, setTyped] = useState<string | null>(null)
  return (
    <input
      className="date"
      type="date"
      aria-label={label}
      value={typed ?? value}
      onChange={(event) => {
        setTyped(event.target.value)
        // While a year is typed, the field has dates such as 0002-12-31.
        if (event.target.value > '1980') onChange(event.target.value)
      }}
      onBlur={() => setTyped(null)}
    />
  )
}
