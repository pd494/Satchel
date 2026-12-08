import { useVirtualizer } from "@tanstack/react-virtual"
import { clsx } from "clsx"
import { useRef } from "react"

import { Card } from "@/components/Card/Card"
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
  const scrollRef = useRef<HTMLDivElement>(null)
  const gap = columns > 2 ? 12 : 8
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    getItemKey: (index) => items[index]?.id ?? index,
    estimateSize: (index) => (items[index]?.imageUrl ? 220 : 90),
    lanes: columns,
    gap,
    overscan: 6,
  })

  return (
    <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-[max(10px,var(--sl))] desk:px-6">
      <div
        className="relative mx-auto mb-[calc(40px+var(--sb))] max-w-[1400px]"
        style={{ height: virtualizer.getTotalSize() }}
      >
        {virtualizer.getVirtualItems().map((row) => {
          const item = items[row.index]
          if (!item) return null
          return (
            <button
              key={row.key}
              ref={virtualizer.measureElement}
              data-index={row.index}
              className={clsx(
                "absolute block text-left transition-transform duration-150 ease-soft active:scale-[.97]",
                item.fresh && "animate-card-rise",
              )}
              style={{
                width: `calc((100% - ${gap * (columns - 1)}px) / ${columns})`,
                left: `calc(${row.lane} * (100% + ${gap}px) / ${columns})`,
                top: row.start,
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
