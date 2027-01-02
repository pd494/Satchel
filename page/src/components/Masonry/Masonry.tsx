import { clsx } from "clsx"
import { useCallback, useState } from "react"
import { flushSync } from "react-dom"

import { Card } from "@/components/Card/Card"
import { Columns } from "@/model/columns"
import type { Saved } from "@/model/saved"

export function Masonry({
  items,
  columns,
  onOpen,
}: {
  items: readonly Saved[]
  columns: number
  onOpen: (item: Saved) => void
}) {
  const [heights, setHeights] = useState<ReadonlyMap<string, number>>(new Map())
  const [observer] = useState(
    () =>
      new ResizeObserver((entries) => {
        const measured = entries.map(
          ({ target }) => [target.getAttribute("data-id") ?? "", (target as HTMLElement).offsetHeight] as const,
        )
        flushSync(() => setHeights((current) => new Map([...current, ...measured])))
      }),
  )
  const measure = useCallback(
    (card: HTMLButtonElement) => {
      observer.observe(card)
      return () => observer.unobserve(card)
    },
    [observer],
  )
  const gap = columns > 2 ? 12 : 8
  const arranged = Columns.arrange(
    items.map((item) => heights.get(String(item.id)) ?? 0),
    columns,
    gap,
  )

  return (
    <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-[max(10px,var(--sl))] desk:px-6">
      <div className="relative mx-auto mb-[calc(40px+var(--sb))] max-w-[1400px]" style={{ height: arranged.height }}>
        {items.map((item, index) => {
          const spot = arranged.spots[index]
          return (
            <button
              key={item.id}
              ref={measure}
              data-id={item.id}
              className={clsx(
                "absolute block text-left transition-transform duration-150 ease-soft active:scale-[.97]",
                item.fresh && "animate-card-rise",
              )}
              style={{
                width: `calc((100% - ${gap * (columns - 1)}px) / ${columns})`,
                left: `calc(${spot?.column ?? 0} * (100% + ${gap}px) / ${columns})`,
                top: spot?.top,
              }}
              onClick={() => onOpen(item)}
            >
              <Card item={item} />
            </button>
          )
        })}
      </div>
    </div>
  )
}
