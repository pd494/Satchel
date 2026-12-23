import { useQuery } from "@tanstack/react-query"
import { useDeferredValue, useMemo, useState, useSyncExternalStore } from "react"

import { Apps } from "@/components/Apps/Apps"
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
      <header className="flex items-center gap-3 px-4 pt-[calc(var(--st)+14px)] desk:px-6 desk:pt-5">
        <img className="size-8 rounded-full object-cover desk:size-[34px]" src="/avatar.png" alt="" />
        <div className="min-w-0 flex-1">
          <h1 className="truncate font-gs text-[24px] leading-none font-bold tracking-[-.03em] desk:text-[26px]">
            {Page.TITLE}
          </h1>
          <p className="mt-1.5 text-[13px] text-gray">{items.length.toLocaleString("en-US")} saved</p>
        </div>
        {signedIn ? (
          <div className="flex flex-none gap-2">
            <Apps desktop={desktop} />
            <Privacy desktop={desktop} isPublic={isPublic} />
          </div>
        ) : null}
      </header>
      <nav className="flex gap-2 px-3 py-3 desk:px-6">
        <SearchField value={search} desktop={desktop} onChange={setSearch} />
        <FilterMenu items={items} filters={filters} onChange={setFilters} />
      </nav>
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
