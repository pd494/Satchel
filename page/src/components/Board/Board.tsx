import { useQuery } from "@tanstack/react-query"
import { clsx } from "clsx"
import { useDeferredValue, useMemo, useState, useSyncExternalStore } from "react"

import { Detail } from "@/components/Detail/Detail"
import { EmptyState } from "@/components/EmptyState/EmptyState"
import { FilterMenu } from "@/components/FilterMenu/FilterMenu"
import { Masonry } from "@/components/Masonry/Masonry"
import { Privacy } from "@/components/Privacy/Privacy"
import { SearchField } from "@/components/SearchField/SearchField"
import { Sheet } from "@/components/Sheet/Sheet"
import { Filters } from "@/model/filters"
import { Page } from "@/model/page"
import { Queries } from "@/model/queries"
import type { Saved } from "@/model/saved"
import { Screen } from "@/model/screen"

const EMPTY: readonly Saved[] = []

export function Board({ isPublic, signedIn }: { isPublic: boolean; signedIn: boolean }) {
  const columns = useSyncExternalStore(Screen.subscribe, Screen.columns)
  const desktop = columns > 2
  const items = useQuery(Queries.items).data ?? EMPTY
  const [search, setSearch] = useState("")
  const [filters, setFilters] = useState(Filters.NONE)
  const [detail, setDetail] = useState<{ item: Saved; open: boolean } | null>(null)
  const query = useDeferredValue(search.trim().toLowerCase())
  const matching = useMemo(() => items.filter((item) => filters.admits(item, query)), [items, filters, query])
  const detailItem = detail && (items.find((item) => item.id === detail.item.id) ?? detail.item)
  const detailOpen = detail !== null && detail.open && items.some((item) => item.id === detail.item.id)

  return (
    <main className="flex h-full flex-col bg-white">
      <header className="px-[max(10px,var(--sl))] pt-[calc(var(--st)+14px)] pb-3 desk:px-6 desk:pt-[18px] desk:pb-3.5">
        <div className="mx-auto grid max-w-[1400px] grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2 gap-y-3 desk:grid-cols-[minmax(0,auto)_minmax(220px,1fr)_auto_auto] wide:grid-cols-[minmax(0,1fr)_minmax(0,360px)_auto_minmax(0,1fr)]">
          <div className={clsx("flex min-w-0 items-center gap-3 desk:mr-2", !signedIn && "max-desk:col-span-full")}>
            <img className="size-8 flex-none rounded-full object-cover desk:size-[34px]" src="/avatar.png" alt="" />
            <h1 className="truncate font-gs text-[24px] leading-[1.2] font-bold tracking-[-.03em] desk:text-[26px]">
              {Page.TITLE}
            </h1>
          </div>
          <SearchField value={search} desktop={desktop} onChange={setSearch} />
          <FilterMenu items={items} filters={filters} onChange={setFilters} />
          {signedIn ? (
            <div className="justify-self-end max-desk:col-start-2 max-desk:row-start-1">
              <Privacy desktop={desktop} isPublic={isPublic} />
            </div>
          ) : null}
        </div>
      </header>
      {matching.length > 0 ? (
        <Masonry items={matching} columns={columns} onOpen={(item) => setDetail({ item, open: true })} />
      ) : (
        <EmptyState query={query} hasItems={items.length > 0} />
      )}
      <Sheet
        desktop={desktop}
        open={detailOpen}
        onOpenChange={(open) => setDetail((current) => current && { ...current, open })}
        title={detailItem?.kindName ?? ""}
      >
        {detailItem ? <Detail key={detailItem.id} item={detailItem} canDelete={signedIn} /> : null}
      </Sheet>
    </main>
  )
}
