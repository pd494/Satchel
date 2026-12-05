import {
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type CSSProperties,
} from "react"

import { FilterMenu } from "@/components/FilterMenu"
import { SearchIcon } from "@/components/icons"
import { DesktopDetail, PhoneDetail } from "@/components/ItemDetail"
import { COLUMN_GAP_DESKTOP, COLUMN_GAP_PHONE, Masonry, type Motion } from "@/components/Masonry"
import { PhoneSheet, SheetScaleContext } from "@/components/PhoneSheet"
import { PrivacyPopoverBody, PrivacySheetBody } from "@/components/PrivacyPanel"
import { PrivacyPill } from "@/components/PrivacyPill"
import { Dialog, DialogContent } from "@/components/ui/dialog"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { matchesKinds, matchesQuery, NO_FILTERS, savedInRange, type Filters } from "@/filters"
import { useDesktop } from "@/hooks/use-media-query"
import { formatCount } from "@/lib/format"
import { cn } from "@/lib/utils"
import type { Item } from "@/types"

const PAGE_SIZE = 60

function subscribeToResize(notify: () => void) {
  window.addEventListener("resize", notify)
  return () => window.removeEventListener("resize", notify)
}

function currentColumnCount() {
  if (innerWidth >= 1000) return 4
  if (innerWidth >= 700) return 3
  return 2
}

function EmptyState({
  query,
  hasItems,
  onClearFilters,
}: {
  query: string
  hasItems: boolean
  onClearFilters: () => void
}) {
  const heading = "mb-[5px] block font-gs text-[17px] font-semibold text-ink"
  return (
    <div className="px-[30px] py-[60px] text-center text-[14px] text-gray desk:py-20">
      {query ? (
        <>
          <b className={heading}>No matches</b>
          Nothing matches "{query}". Text Satchel to search deeper.
        </>
      ) : !hasItems ? (
        <>
          <b className={heading}>Nothing saved yet</b>
          Text Satchel a link, photo, or note, and it shows up here.
        </>
      ) : (
        <>
          <b className={heading}>Nothing here</b>
          No saves match these filters.{" "}
          <button className="mx-auto mt-2.5 block text-[14px] font-semibold text-blue" onClick={onClearFilters}>
            Clear filters
          </button>
        </>
      )}
    </div>
  )
}

export function Board({
  username,
  items,
  isPublic,
  signedIn,
  onVisibilityChange,
}: {
  username: string
  items: Item[]
  isPublic: boolean
  signedIn: boolean
  onVisibilityChange: (isPublic: boolean) => void
}) {
  const desktop = useDesktop()
  const columnCount = useSyncExternalStore(subscribeToResize, currentColumnCount)
  const screenRef = useRef<HTMLDivElement>(null)
  const searchRef = useRef<HTMLInputElement>(null)
  const moreRef = useRef<HTMLDivElement>(null)

  const [searchText, setSearchText] = useState("")
  const [filters, setFilters] = useState<Filters>(NO_FILTERS)
  const [motion, setMotion] = useState<Motion>("rise")
  const [shown, setShown] = useState(PAGE_SIZE)
  const [scrolled, setScrolled] = useState(false)
  const [detailItem, setDetailItem] = useState<Item | null>(null)
  const [detailOpen, setDetailOpen] = useState(false)
  const [privacyOpen, setPrivacyOpen] = useState(false)
  const [sheeted, setSheeted] = useState(false)
  const [dragProgress, setDragProgress] = useState<number | null>(null)
  const [layoutKey, setLayoutKey] = useState(`${desktop}-${columnCount}`)

  const currentLayoutKey = `${desktop}-${columnCount}`
  if (layoutKey !== currentLayoutKey) {
    setLayoutKey(currentLayoutKey)
    setMotion("still")
    setDetailOpen(false)
    setPrivacyOpen(false)
  }

  const query = searchText.trim().toLowerCase()
  const visibleItems = useMemo(
    () =>
      items.filter(
        (item) => matchesKinds(item, filters) && savedInRange(item, filters) && matchesQuery(item, query),
      ),
    [items, filters, query],
  )
  const pagedItems = useMemo(() => visibleItems.slice(0, shown), [visibleItems, shown])
  const hasMore = visibleItems.length > shown

  const sheetScale = useMemo(() => ({ setSheeted, setDragProgress }), [])

  useEffect(() => {
    const sentinel = moreRef.current
    const screen = screenRef.current
    if (!sentinel || !screen) return
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) setShown((count) => count + PAGE_SIZE)
      },
      { root: screen, rootMargin: "600px" },
    )
    observer.observe(sentinel)
    return () => observer.disconnect()
  }, [hasMore])

  useEffect(() => {
    function focusSearchOnShortcut(event: KeyboardEvent) {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault()
        searchRef.current?.focus()
        searchRef.current?.select()
      }
    }
    document.addEventListener("keydown", focusSearchOnShortcut)
    return () => document.removeEventListener("keydown", focusSearchOnShortcut)
  }, [])

  useEffect(() => {
    if (!signedIn) setPrivacyOpen(false)
  }, [signedIn])

  function updateScrolled() {
    const top = screenRef.current?.scrollTop ?? 0
    setScrolled(top > (desktop ? 4 : 74))
  }

  useEffect(updateScrolled, [desktop])

  function changeSearch(text: string) {
    setSearchText(text)
    setShown(PAGE_SIZE)
    setMotion("still")
  }

  function changeFilters(next: Filters, nextMotion: Motion) {
    setFilters(next)
    setShown(PAGE_SIZE)
    setMotion(nextMotion)
  }

  function openItem(item: Item) {
    setDetailItem(item)
    setDetailOpen(true)
  }

  const progress = dragProgress ?? (sheeted && !desktop ? 0 : 1)
  const wrapStyle: CSSProperties =
    progress === 1
      ? {}
      : {
          transform: `translateY(${54 * (1 - progress)}px) scale(${0.92 + 0.08 * progress})`,
          borderRadius: 16 * (1 - progress),
        }

  const title = `${username}'s satchel`
  const count = `${formatCount(items.length)} saved`
  const shortcutHint = /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘K" : "Ctrl K"

  return (
    <SheetScaleContext value={sheetScale}>
      <div className="group/app absolute inset-0 overflow-hidden" data-scrolled={scrolled ? "" : undefined}>
        <div
          className={cn(
            "absolute inset-0 origin-[50%_0] overflow-hidden bg-white transition-[transform,border-radius] duration-[420ms] ease-sheet",
            dragProgress !== null && "transition-none",
          )}
          style={wrapStyle}
        >
          <div
            ref={screenRef}
            className="absolute inset-0 overflow-y-auto overscroll-contain [scrollbar-width:none] [&::-webkit-scrollbar]:hidden desk:[scrollbar-width:thin] desk:[&::-webkit-scrollbar]:block desk:[&::-webkit-scrollbar]:w-2.5"
            onScroll={updateScrolled}
          >
            {!desktop && (
              <div className="pt-[calc(var(--st)+14px)] pr-[max(16px,var(--sr))] pb-9 pl-[max(16px,var(--sl))]">
                <div className="flex items-center justify-between">
                  <img className="block size-8 rounded-full object-cover" src="/avatar.png" alt="" />
                  {signedIn && <PrivacyPill isPublic={isPublic} onClick={() => setPrivacyOpen(true)} />}
                </div>
                <h1 className="mt-2 font-gs text-[32px] leading-[1.05] font-bold tracking-[-.035em] [overflow-wrap:anywhere]">
                  {title}
                </h1>
                <div className="mt-1.5 text-[13px] text-gray">{count}</div>
              </div>
            )}
            <div
              className={cn(
                "sticky top-0 z-10 mt-[calc(-34px_-_var(--st))] grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2 pt-(--st) pr-[max(12px,var(--sr))] pb-2.5 pl-[max(12px,var(--sl))] transition-[background,box-shadow] duration-[250ms]",
                "after:pointer-events-none after:absolute after:inset-x-0 after:top-full after:h-[18px] after:bg-[linear-gradient(rgba(255,255,255,.8),rgba(255,255,255,0))] after:opacity-0 after:transition-opacity after:duration-200 after:content-[''] group-data-[scrolled]/app:bg-white/78 group-data-[scrolled]/app:backdrop-blur-[20px] group-data-[scrolled]/app:backdrop-saturate-[180%] group-data-[scrolled]/app:after:opacity-100",
                "desk:m-0 desk:grid-cols-[minmax(0,auto)_minmax(140px,1fr)_auto_auto] desk:gap-x-2 desk:bg-white/82 desk:pt-[18px] desk:pr-[max(24px,calc((100%_-_1352px)/2))] desk:pb-3.5 desk:pl-[max(24px,calc((100%_-_1352px)/2))] desk:backdrop-blur-[20px] desk:backdrop-saturate-[180%] desk:after:bg-[linear-gradient(rgba(255,255,255,.82),rgba(255,255,255,0))]",
                "wide:grid-cols-[minmax(0,1fr)_minmax(0,360px)_auto_minmax(0,1fr)]",
              )}
            >
              {!desktop && (
                <div
                  className={cn(
                    "pointer-events-none col-span-full h-[34px] translate-y-1 truncate px-10 text-center text-[15px] leading-[34px] font-semibold whitespace-nowrap opacity-0 transition-[opacity,translate] duration-200",
                    "group-data-[scrolled]/app:translate-y-0 group-data-[scrolled]/app:opacity-100",
                  )}
                >
                  {title}
                </div>
              )}
              {desktop && (
                <div className="mr-2 flex min-w-0 items-center gap-3">
                  <img className="size-[34px] flex-none rounded-full object-cover" src="/avatar.png" alt="" />
                  <div className="min-w-0">
                    <h1 className="m-0 truncate font-gs text-[26px] leading-none font-bold tracking-[-.03em] whitespace-nowrap">
                      {title}
                    </h1>
                    <div className="mt-1.5 text-[13px] text-gray">{count}</div>
                  </div>
                </div>
              )}
              <label className="flex h-[38px] items-center gap-[7px] rounded-xl bg-[rgba(118,118,128,.12)] px-2.5 desk:h-8 desk:rounded-lg desk:bg-[rgba(118,118,128,.1)] desk:px-[9px] desk:shadow-[inset_0_0_0_.5px_rgba(0,0,0,.04)] desk:transition-[box-shadow,background] desk:duration-150 desk:focus-within:bg-white desk:focus-within:shadow-[0_0_0_3.5px_rgba(11,132,254,.35),inset_0_0_0_1px_rgba(11,132,254,.6)]">
                <SearchIcon />
                <input
                  ref={searchRef}
                  className="min-w-0 flex-1 appearance-none rounded-none border-0 bg-transparent p-0 text-[16px] text-ink outline-0 placeholder:text-gray desk:text-[13.5px] desk:placeholder:text-[#8e8e93] [&::-webkit-search-cancel-button]:hidden"
                  type="search"
                  inputMode="search"
                  enterKeyHint="search"
                  autoCapitalize="none"
                  autoCorrect="off"
                  autoComplete="off"
                  spellCheck={false}
                  placeholder={desktop ? "Search your satchel" : "Search"}
                  aria-label="Search your satchel"
                  value={searchText}
                  onChange={(event) => changeSearch(event.target.value)}
                />
                {desktop && !searchText && (
                  <span
                    className="rounded-[4px] px-[5px] py-px text-[11px] text-[#8e8e93] shadow-[inset_0_0_0_.5px_rgba(0,0,0,.2)]"
                    aria-hidden="true"
                  >
                    {shortcutHint}
                  </span>
                )}
                {searchText && (
                  <button
                    className="grid size-[18px] flex-none place-items-center rounded-full bg-[#aeaeb2]"
                    aria-label="Clear"
                    onClick={(event) => {
                      event.preventDefault()
                      changeSearch("")
                      searchRef.current?.focus()
                    }}
                  >
                    <svg width="8" height="8" viewBox="0 0 8 8" aria-hidden="true">
                      <path d="M1 1l6 6m0-6-6 6" stroke="#fff" strokeWidth="1.6" strokeLinecap="round" />
                    </svg>
                  </button>
                )}
              </label>
              <FilterMenu items={items} filters={filters} onFiltersChange={changeFilters} />
              {desktop && signedIn && (
                <div className="ml-2 flex justify-end">
                  <Popover open={privacyOpen} onOpenChange={setPrivacyOpen} modal>
                    <PopoverTrigger asChild>
                      <PrivacyPill isPublic={isPublic} />
                    </PopoverTrigger>
                    <PopoverContent>
                      <PrivacyPopoverBody isPublic={isPublic} onChange={onVisibilityChange} />
                    </PopoverContent>
                  </Popover>
                </div>
              )}
            </div>
            {visibleItems.length === 0 ? (
              <EmptyState
                query={query}
                hasItems={items.length > 0}
                onClearFilters={() => changeFilters(NO_FILTERS, "fade")}
              />
            ) : (
              <Masonry
                items={pagedItems}
                columnCount={columnCount}
                motion={motion}
                gap={desktop ? COLUMN_GAP_DESKTOP : COLUMN_GAP_PHONE}
                onOpen={openItem}
              />
            )}
            <div ref={moreRef} className={cn("h-px", !hasMore && "hidden")} />
          </div>
        </div>
      </div>
      {desktop && (
        <Dialog open={detailOpen} onOpenChange={setDetailOpen}>
          <DialogContent>{detailItem && <DesktopDetail item={detailItem} />}</DialogContent>
        </Dialog>
      )}
      {!desktop && (
        <PhoneSheet open={detailOpen} onOpenChange={setDetailOpen}>
          {detailItem && <PhoneDetail item={detailItem} />}
        </PhoneSheet>
      )}
      {!desktop && signedIn && (
        <PhoneSheet open={privacyOpen} onOpenChange={setPrivacyOpen}>
          <PrivacySheetBody isPublic={isPublic} onChange={onVisibilityChange} />
        </PhoneSheet>
      )}
    </SheetScaleContext>
  )
}
