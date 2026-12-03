import { useLayoutEffect, useRef, useState } from "react"

import { cardClassName, CardBody } from "@/components/Card"
import { cn } from "@/lib/utils"
import type { Item } from "@/types"

export type Motion = "rise" | "still" | "fade"

export const COLUMN_GAP_PHONE = 8
export const COLUMN_GAP_DESKTOP = 12

const FINE_POINTER_HOVER = "[@media(hover:hover)_and_(pointer:fine)]:desk:hover"

const GRID_CLASS =
  "mx-auto flex max-w-[1400px] items-start gap-2 pt-0.5 pr-[max(10px,var(--sr))] pb-[calc(40px+var(--sb))] pl-[max(10px,var(--sl))] desk:gap-3 desk:pt-1 desk:pr-[max(24px,var(--sr))] desk:pl-[max(24px,var(--sl))]"
const COLUMN_CLASS = "flex min-w-0 flex-1 flex-col gap-2 desk:gap-3"

const MOTION_CLASS: Record<Motion, string> = {
  rise: "animate-card-rise",
  fade: "animate-card-fade",
  still: "",
}

function placeInShortestColumn(items: Item[], heights: number[], columnCount: number, gap: number) {
  const columns: Item[][] = Array.from({ length: columnCount }, () => [])
  const columnHeights: number[] = Array.from({ length: columnCount }, () => 0)
  items.forEach((item, index) => {
    let shortest = 0
    for (let column = 1; column < columnCount; column++) {
      if (columnHeights[column]! < columnHeights[shortest]!) shortest = column
    }
    columns[shortest]!.push(item)
    columnHeights[shortest]! += (heights[index] ?? 0) + gap
  })
  return columns
}

function ItemCard({
  item,
  delay,
  motion,
  onOpen,
}: {
  item: Item
  delay: number
  motion: Motion
  onOpen: (item: Item) => void
}) {
  return (
    <div
      role="button"
      tabIndex={0}
      className={cn(
        cardClassName(item),
        "cursor-pointer transition-[transform,box-shadow] duration-[160ms,200ms] ease-soft active:scale-[.97]",
        item.kind === "note"
          ? `${FINE_POINTER_HOVER}:[&_.bubble]:brightness-[1.06]`
          : `${FINE_POINTER_HOVER}:-translate-y-0.5 ${FINE_POINTER_HOVER}:shadow-[0_0_0_.5px_rgba(0,0,0,.06),0_2px_4px_rgba(0,0,0,.04),0_10px_24px_rgba(0,0,0,.08)]`,
        MOTION_CLASS[motion],
      )}
      style={{ animationDelay: `${delay}ms` }}
      onClick={() => onOpen(item)}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault()
          onOpen(item)
        }
      }}
    >
      <CardBody item={item} />
    </div>
  )
}

export function Masonry({
  items,
  columnCount,
  motion,
  gap = COLUMN_GAP_PHONE,
  onOpen,
}: {
  items: Item[]
  columnCount: number
  motion: Motion
  gap?: number
  onOpen: (item: Item) => void
}) {
  const rulerRef = useRef<HTMLDivElement>(null)
  const [columns, setColumns] = useState<Item[][]>([])

  useLayoutEffect(() => {
    const ruler = rulerRef.current
    if (!ruler) return
    const heights = [...ruler.querySelectorAll<HTMLElement>("[data-ruler-card]")].map(
      (card) => card.offsetHeight,
    )
    setColumns(placeInShortestColumn(items, heights, columnCount, gap))
  }, [items, columnCount, gap])

  const emptyColumns = Array.from({ length: columnCount - 1 }, (_, index) => index)
  return (
    <>
      <div className={cn(GRID_CLASS, "relative")}>
        {columns.map((column, index) => (
          <div key={index} className={COLUMN_CLASS}>
            {column.map((item) => (
              <ItemCard
                key={item.id}
                item={item}
                delay={Math.min(items.indexOf(item), 8) * 35}
                motion={motion}
                onOpen={onOpen}
              />
            ))}
          </div>
        ))}
      </div>
      <div
        ref={rulerRef}
        inert
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-0 top-0 h-0 overflow-hidden"
      >
        <div className={cn(GRID_CLASS, "invisible")}>
          <div className="min-w-0 flex-1">
            {items.map((item) => (
              <div key={item.id} data-ruler-card className={cardClassName(item)}>
                <CardBody item={item} />
              </div>
            ))}
          </div>
          {emptyColumns.map((index) => (
            <div key={index} className="min-w-0 flex-1" />
          ))}
        </div>
      </div>
    </>
  )
}
