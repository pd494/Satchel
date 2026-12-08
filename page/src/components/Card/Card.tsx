import { clsx } from "clsx"
import { Bell, Play } from "lucide-react"

import type { Saved } from "@/model/saved"

const TITLE_CLASS = "line-clamp-3 text-[13px] leading-[1.25] font-semibold [overflow-wrap:anywhere]"
const META_CLASS = "mt-[3px] truncate text-[11.5px] text-gray"
const PIN_CLASS =
  "absolute top-[45%] left-1/2 size-6 -translate-1/2 rounded-full border-[3px] border-white bg-blue shadow-[0_2px_8px_rgba(0,0,0,.25)]"

export function Card({ item }: { item: Saved }) {
  return (
    <div
      className={clsx(
        "overflow-hidden rounded-[18px] desk:rounded-[14px]",
        item.kind === "note" && "text-left",
        item.kind === "reminder" && "border-[1.5px] border-dashed border-seam bg-white",
        item.kind !== "note" && item.kind !== "reminder" && "bg-tint shadow-[0_0_0_.5px_rgba(0,0,0,.05)]",
      )}
    >
      {item.imageUrl ? (
        <img
          className="block w-full bg-[#e5e5ea] object-cover"
          src={item.imageUrl}
          style={{ aspectRatio: item.aspectRatio }}
          alt=""
        />
      ) : null}
      <CardBody item={item} />
    </div>
  )
}

function CardBody({ item }: { item: Saved }) {
  switch (item.kind) {
    case "image":
      return null
    case "video":
      return (
        <p className="flex items-center gap-1.5 p-[11px] text-[13px] font-semibold">
          <Play size={13} fill="currentColor" aria-hidden />
          {item.title ?? "Video"}
        </p>
      )
    case "note":
      return (
        <>
          <p className="bubble">
            <span className="line-clamp-6 whitespace-pre-line">{item.text}</span>
          </p>
          <p className={clsx(META_CLASS, "px-1")}>Note · {item.savedLabel}</p>
        </>
      )
    case "reminder":
      return (
        <div className="flex gap-2 p-[11px] text-blue">
          <Bell size={16} aria-hidden />
          <div className="min-w-0 flex-1">
            <p className={clsx(TITLE_CLASS, "text-ink")}>{item.title}</p>
            <span className="mt-[7px] inline-block max-w-full truncate rounded-[9px] bg-blue/10 px-2 py-[3px] text-[11px] font-semibold">
              {item.when}
            </span>
          </div>
        </div>
      )
    case "voice":
      return (
        <p className="p-[11px] text-[12px] leading-[1.32] text-[#48484a] [overflow-wrap:anywhere]">
          <span className="mb-[7px] flex size-7 items-center justify-center rounded-full bg-blue text-white">
            <Play size={11} fill="currentColor" aria-hidden />
          </span>
          {item.text ? `“${item.text}”` : "Voice memo"}
        </p>
      )
    case "location":
      return (
        <>
          <div className="map" style={{ aspectRatio: 1.6 }}>
            <span className={PIN_CLASS} />
          </div>
          <p className={clsx(TITLE_CLASS, "p-[11px]")}>{item.title}</p>
        </>
      )
    case "contact":
    case "file":
    case "link":
      return (
        <div className="p-[11px]">
          <p className={TITLE_CLASS}>{item.title}</p>
          <p className={META_CLASS}>{item.domain ?? item.kindName}</p>
        </div>
      )
  }
}
