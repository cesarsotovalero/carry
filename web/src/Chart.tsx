import { useEffect, useId, useRef, useState } from 'react'
import { step as roundStep } from './format'

export interface Series {
  name: string
  values: number[]
  /** A class that sets the color. */
  tone: string
  /** An area starts from zero, or from the top of another series. */
  area?: 'zero' | number[]
  /** The value stays until the next one. */
  steps?: boolean
}

interface Props {
  title: string
  x: number[]
  showX: (x: number) => string
  /** Marks on the horizontal axis. */
  ticks: { at: number; text: string }[]
  series: Series[]
  showY: (y: number) => string
  /** A level to compare with. */
  level?: { name: string; at: number }
  /** The position that is shown when nobody points at the chart. By default the last one. */
  at?: number
  height?: number
}

/** Lines and areas over one horizontal axis. The legend shows the values at the position under the pointer. */
export function Chart({ title, x, showX, ticks, series, showY, level, at, height = 300 }: Props) {
  const [width, setWidth] = useState(800)
  const [pointed, setPointed] = useState<number | null>(null)
  const box = useRef<HTMLDivElement>(null)
  const id = useId()
  useEffect(() => {
    if (!box.current) return
    const observer = new ResizeObserver(([entry]) => entry && setWidth(entry.contentRect.width))
    observer.observe(box.current)
    return () => observer.disconnect()
  }, [])

  const all = [...series.flatMap((s) => s.values), level?.at ?? 0, 0]
  const [low, high] = [Math.min(...all), Math.max(...all)]
  const unit = roundStep(high - low || 1)
  // A little less than nothing stays below the axis, without a mark of its own.
  const bottom = low < -0.05 * high ? Math.floor(low / unit) * unit : 0
  const top = Math.ceil(high / unit) * unit || unit
  const marks = Array.from({ length: Math.round((top - bottom) / unit) + 1 }, (_, i) => bottom + i * unit)
  const [left, right, above, below] = [56, 20, 10, 26]
  const [first, last] = [x[0] ?? 0, x.at(-1) ?? 1]
  const px = (value: number) => left + ((value - first) / (last - first || 1)) * (width - left - right)
  const py = (value: number) => height - below - ((value - bottom) / (top - bottom)) * (height - above - below)

  const line = (values: number[], steps?: boolean) =>
    values
      .map((value, i) => {
        const point = `${px(x[i] ?? 0).toFixed(1)},${py(value).toFixed(1)}`
        return steps && i > 0 ? `${px(x[i] ?? 0).toFixed(1)},${py(values[i - 1] ?? 0).toFixed(1)} ${point}` : point
      })
      .join(' L')
  const reversed = (values: number[]) => line(values).split(' L').reverse().join(' L')

  const shown = pointed ?? at ?? x.length - 1
  const nearest = (clientX: number) => {
    const from = box.current?.getBoundingClientRect().left ?? 0
    const value = first + ((clientX - from - left) / (width - left - right)) * (last - first)
    return x.reduce((best, _, i) => (Math.abs((x[i] ?? 0) - value) < Math.abs((x[best] ?? 0) - value) ? i : best), 0)
  }
  const move = (by: number) => setPointed(Math.min(x.length - 1, Math.max(0, shown + by)))

  return (
    <figure className="chart">
      <figcaption id={id} className="legend">
        <span className="where">{showX(x[shown] ?? 0)}</span>
        {series.map((s) => (
          <span key={s.name} className={s.tone}>
            <i className={s.area ? 'key area' : 'key'} aria-hidden="true" />
            {s.name} <b>{showY(s.values[shown] ?? 0)}</b>
          </span>
        ))}
        {level && (
          <span className="level">
            <i className="key" aria-hidden="true" />
            {level.name} <b>{showY(level.at)}</b>
          </span>
        )}
      </figcaption>
      <div ref={box}>
        <svg
          width={width}
          height={height}
          role="img"
          tabIndex={0}
          aria-label={`${title}. Arrow keys move along the chart.`}
          aria-describedby={id}
          onPointerMove={(event) => setPointed(nearest(event.clientX))}
          onPointerDown={(event) => setPointed(nearest(event.clientX))}
          onPointerLeave={() => setPointed(null)}
          onKeyDown={(event) => {
            const by = { ArrowLeft: -1, ArrowRight: 1, Home: -x.length, End: x.length }[event.key]
            if (by) {
              event.preventDefault()
              move(by)
            }
          }}
          onBlur={() => setPointed(null)}
        >
          {marks.map((mark) => (
            <g key={mark} className={mark === 0 ? 'grid zero' : 'grid'}>
              <line x1={left} x2={width - right} y1={py(mark)} y2={py(mark)} />
              <text x={left - 8} y={py(mark)} dy="0.35em" textAnchor="end">
                {showY(mark)}
              </text>
            </g>
          ))}
          {ticks.map((tick) => (
            <text key={tick.at} className="tick" x={px(tick.at)} y={height - 6} textAnchor="middle">
              {tick.text}
            </text>
          ))}
          {series.map(
            (s) =>
              s.area && (
                <path
                  key={s.name}
                  className={`fill ${s.tone}`}
                  d={
                    s.area === 'zero'
                      ? `M${px(first)},${py(0)} L${line(s.values, s.steps)} L${px(last)},${py(0)} Z`
                      : `M${line(s.values)} L${reversed(s.area)} Z`
                  }
                />
              ),
          )}
          {level && <line className="level" x1={left} x2={width - right} y1={py(level.at)} y2={py(level.at)} />}
          {series.map((s) => (
            <path key={s.name} className={`line ${s.tone}`} d={`M${line(s.values, s.steps)}`} />
          ))}
          <line className="cross" x1={px(x[shown] ?? 0)} x2={px(x[shown] ?? 0)} y1={above} y2={height - below} />
          {series.map((s) => (
            <circle key={s.name} className={s.tone} cx={px(x[shown] ?? 0)} cy={py(s.values[shown] ?? 0)} r="4.5" />
          ))}
        </svg>
      </div>
      <details>
        <summary>Show as a table</summary>
        <div className="scroll">
          <table>
            <thead>
              <tr>
                <th scope="col" />
                {series.map((s) => (
                  <th key={s.name} scope="col">
                    {s.name}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {x.map((value, i) => (
                <tr key={value}>
                  <th scope="row">{showX(value)}</th>
                  {series.map((s) => (
                    <td key={s.name}>{showY(s.values[i] ?? 0)}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </figure>
  )
}
