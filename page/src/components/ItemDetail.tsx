import { useState, type ReactNode } from "react"

import { CardBody, cardClassName, Favicon, WaveBars } from "@/components/Card"
import { KindIcon, PlayIcon } from "@/components/icons"
import { DialogClose, DialogTitle } from "@/components/ui/dialog"
import { DrawerClose, DrawerTitle } from "@/components/ui/drawer"
import { clampAspectRatio, savedLabel, webUrl } from "@/lib/format"
import { kindName } from "@/kinds"
import { cn } from "@/lib/utils"
import type { Item } from "@/types"

const FALLBACK_TITLES: Partial<Record<Item["kind"], string>> = {
  note: "Note",
  voice: "Voice memo",
  video: "Video",
}

function detailParts(item: Item) {
  const title =
    item.title || item.domain || FALLBACK_TITLES[item.kind] || "Photo"
  const meta = item.domain ? (
    <>
      <Favicon item={item} />
      {item.domain} · Link
    </>
  ) : (
    `${kindName(item.kind).replace(/s$/, "")} · ${item.when || `saved ${savedLabel(item)}`}`
  )
  const url = item.kind === "link" ? webUrl(item.url) : ""
  return { title, meta, url }
}

function Why({ item, layout }: { item: Item; layout: "phone" | "desktop" }) {
  if (!item.why) return null
  return (
    <div
      className={cn(
        "border-[1.5px] border-dashed border-seam bg-white",
        layout === "phone" ? "mx-3.5 mt-3.5 rounded-[13px] px-[13px] py-[11px]" : "mt-3.5 rounded-[10px] px-3 py-2.5",
      )}
    >
      <h4
        className={cn(
          "m-0 font-semibold tracking-[.06em] text-gray uppercase",
          layout === "phone" ? "text-[10.5px]" : "text-[10px]",
        )}
      >
        Why you saved it
      </h4>
      <p
        className={cn(
          "mt-1 leading-[1.35] [overflow-wrap:anywhere]",
          layout === "phone" ? "text-[14px]" : "text-[13.5px]",
        )}
      >
        “{item.why}”
      </p>
    </div>
  )
}

function HeroImage({ item }: { item: Item }) {
  const [failed, setFailed] = useState(false)
  if (failed || !item.imageUrl) return null
  return (
    <div className="mx-3.5 mt-0.5 overflow-hidden rounded-2xl">
      <img
        className="block max-h-[300px] w-full object-cover"
        src={item.imageUrl}
        style={{ aspectRatio: clampAspectRatio(item.aspectRatio) }}
        alt=""
        onError={() => setFailed(true)}
      />
    </div>
  )
}

function PhoneHero({ item }: { item: Item }) {
  if (item.imageUrl) return <HeroImage item={item} />
  if (item.kind === "location") {
    return (
      <div className="map mx-3.5 mt-0.5 overflow-hidden rounded-2xl" style={{ aspectRatio: 1.7 }}>
        <span className="absolute top-[45%] left-1/2 size-6 -translate-x-1/2 -translate-y-1/2 rounded-full border-[3px] border-white bg-blue shadow-[0_2px_8px_rgba(0,0,0,.25)]" />
      </div>
    )
  }
  if (item.kind === "note") {
    return (
      <div className="mx-4 mt-0.5">
        <div className="bubble px-3.5 py-2.5 text-[17px] whitespace-pre-line">{item.text}</div>
      </div>
    )
  }
  if (item.kind === "voice") {
    return (
      <div className="mx-3.5 mt-0.5 overflow-hidden rounded-2xl bg-white p-3.5">
        <div className="flex items-center gap-[7px]">
          <span className="grid size-9 flex-none place-items-center rounded-full bg-blue">
            <PlayIcon width={12} height={13} />
          </span>
          <WaveBars count={34} played={9} height={34} />
        </div>
        {item.text && (
          <div className="mt-[7px] text-[14px] leading-[1.32] text-[#48484a] [overflow-wrap:anywhere]">
            “{item.text}”
          </div>
        )}
      </div>
    )
  }
  return null
}

function DesktopLeft({ item }: { item: Item }) {
  if (item.imageUrl) {
    return (
      <img
        className="block w-full rounded-xl object-cover"
        src={item.imageUrl}
        style={{ aspectRatio: clampAspectRatio(item.aspectRatio) }}
        alt=""
      />
    )
  }
  if (item.kind === "location") {
    return (
      <div className="map rounded-xl" style={{ aspectRatio: 1.4 }}>
        <span className="absolute top-[45%] left-1/2 size-6 -translate-x-1/2 -translate-y-1/2 rounded-full border-[3px] border-white bg-blue shadow-[0_2px_8px_rgba(0,0,0,.25)]" />
      </div>
    )
  }
  if (item.kind === "note") {
    return <div className="bubble px-3.5 py-2.5 text-[17px] whitespace-pre-line">{item.text}</div>
  }
  return (
    <div className={cn(cardClassName(item), item.kind === "reminder" && "rounded-[14px]")}>
      <CardBody item={item} />
    </div>
  )
}

function Meta({ children, className }: { children: ReactNode; className: string }) {
  return <div className={cn("flex items-center gap-1.5 text-gray", className)}>{children}</div>
}

export function PhoneDetail({ item }: { item: Item }) {
  const { title, meta, url } = detailParts(item)
  return (
    <div>
      <div className="mx-auto mt-1.5 h-[5px] w-9 rounded-[3px] bg-[#c7c7cc]" />
      <div className="flex h-[34px] justify-end px-3 pt-1">
        <DrawerClose
          aria-label="Close"
          className="grid size-[30px] place-items-center rounded-full bg-[#e3e3e8]"
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M1.5 1.5l7 7m0-7-7 7" stroke="#8e8e93" strokeWidth="1.8" strokeLinecap="round" />
          </svg>
        </DrawerClose>
      </div>
      <PhoneHero item={item} />
      <DrawerTitle className="px-[18px] pt-3.5 font-gs text-[22px] leading-[1.15] font-semibold tracking-[-.02em] [overflow-wrap:anywhere]">
        {item.kind === "note" ? "" : title}
      </DrawerTitle>
      <Meta className="px-[18px] pt-1 text-[13px] [overflow-wrap:anywhere]">{meta}</Meta>
      <Why item={item} layout="phone" />
      {url && (
        <div className="mx-3.5 mt-3.5 overflow-hidden rounded-[13px] bg-white">
          <a
            className="flex h-11 w-full items-center gap-[11px] px-[13px] text-left text-[15px] text-blue no-underline"
            href={url}
            target="_blank"
            rel="noopener noreferrer"
          >
            <span className="grid w-[22px] flex-none place-items-center">
              <KindIcon name="link" size={17} />
            </span>
            Open link
          </a>
        </div>
      )}
      <div className="h-[calc(40px+var(--sb))]" />
    </div>
  )
}

export function DesktopDetail({ item }: { item: Item }) {
  const { title, meta, url } = detailParts(item)
  return (
    <>
      <div className="flex gap-5 p-5">
        <div className="w-[300px] flex-none">
          <DesktopLeft item={item} />
        </div>
        <div className="min-w-0 flex-1">
          <DialogTitle className="font-gs text-[22px] leading-[1.15] font-semibold tracking-[-.02em] [overflow-wrap:anywhere]">
            {title}
          </DialogTitle>
          <Meta className="mt-[5px] text-[12.5px] [overflow-wrap:anywhere]">{meta}</Meta>
          <Why item={item} layout="desktop" />
        </div>
      </div>
      <div className="flex gap-2 border-t-[.5px] border-[#dcdce0] bg-[#ececee] px-5 pt-3 pb-4">
        <span className="flex-1" />
        {url && (
          <a
            className="flex h-7 items-center gap-1.5 rounded-[7px] bg-blue px-[13px] text-[13px] text-white no-underline transition-transform duration-[160ms] ease-soft active:scale-[.97]"
            href={url}
            target="_blank"
            rel="noopener noreferrer"
          >
            Open link
          </a>
        )}
        <DialogClose className="flex h-7 items-center gap-1.5 rounded-[7px] bg-white px-[13px] text-[13px] shadow-[0_0_0_.5px_rgba(0,0,0,.14),0_1px_1px_rgba(0,0,0,.06)] transition-transform duration-[160ms] ease-soft active:scale-[.97]">
          Done
        </DialogClose>
      </div>
    </>
  )
}
