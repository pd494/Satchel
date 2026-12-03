import { useState } from "react"

import { KindIcon, PlayIcon } from "@/components/icons"
import { clampAspectRatio, savedLabel } from "@/lib/format"
import { cn } from "@/lib/utils"
import type { Item } from "@/types"

const CLAMP_THREE = "line-clamp-3 [overflow-wrap:anywhere]"

function fileExtension(name = "") {
  const dot = name.lastIndexOf(".")
  return dot === -1 ? "FILE" : name.slice(dot + 1).toUpperCase()
}

export function cardClassName(item: Item) {
  return cn(
    "overflow-hidden rounded-[18px] bg-tint shadow-[0_0_0_.5px_rgba(0,0,0,.05)] desk:rounded-[14px]",
    item.kind === "note" && "rounded-none bg-transparent shadow-none desk:rounded-none",
    item.kind === "reminder" &&
      "border-[1.5px] border-dashed border-seam bg-white desk:rounded-[14px]",
  )
}

export function Favicon({ item }: { item: Item }) {
  const letter = (item.domain || "?")[0]!.toUpperCase()
  return (
    <span
      className="grid size-[13px] flex-none place-items-center rounded-[4px] text-[8.5px] font-bold text-white"
      style={{ background: "#7a7a7a" }}
    >
      {letter}
    </span>
  )
}

function MetaLine({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <div
      className={cn(
        "mt-[3px] flex min-w-0 items-center gap-[5px] text-[11.5px] tracking-[.01em] text-gray [overflow-wrap:anywhere]",
        className,
      )}
    >
      {children}
    </div>
  )
}

function MetaText({ children }: { children: React.ReactNode }) {
  return <span className="min-w-0 truncate">{children}</span>
}

function CardImage({
  src,
  aspectRatio,
  onFailed,
}: {
  src: string
  aspectRatio: number
  onFailed?: () => void
}) {
  const [failed, setFailed] = useState(false)
  if (failed) return <div className="bg-[#e5e5ea]" style={{ aspectRatio }} />
  return (
    <img
      className="block w-full bg-[#e5e5ea] object-cover"
      src={src}
      style={{ aspectRatio }}
      alt=""
      onError={() => {
        setFailed(true)
        onFailed?.()
      }}
    />
  )
}

export function WaveBars({ count, played, height }: { count: number; played: number; height: number }) {
  const bars = []
  for (let index = 0; index < count; index++) {
    const barHeight = 6 + Math.round(16 * Math.abs(Math.sin(index * 1.7 + count)))
    bars.push(
      <i
        key={index}
        className={cn("block w-[2.5px] flex-none rounded-[2px]", index < played ? "bg-blue" : "bg-[#aeaeb2]")}
        style={{ height: barHeight }}
      />,
    )
  }
  return <span className="flex flex-1 items-center gap-[2px] overflow-hidden" style={{ height }}>{bars}</span>
}

function LinkCard({ item }: { item: Item }) {
  const [imageFailed, setImageFailed] = useState(false)
  const title = item.title || null
  const name = title || item.domain
  const site = title ? item.domain : "Link"
  const source = (
    <>
      <Favicon item={item} />
      <MetaText>{site}</MetaText>
    </>
  )
  if (item.imageUrl && !imageFailed) {
    return (
      <>
        <div className="relative">
          <CardImage
            src={item.imageUrl}
            aspectRatio={clampAspectRatio(item.aspectRatio)}
            onFailed={() => setImageFailed(true)}
          />
        </div>
        <div className="px-[11px] pt-2 pb-[11px]">
          <div className={cn("text-[13px] leading-[1.25] font-semibold", CLAMP_THREE)}>{name}</div>
          <MetaLine>{source}</MetaLine>
        </div>
      </>
    )
  }
  return (
    <div className="p-3">
      <MetaLine className="m-0">{source}</MetaLine>
      <div className="mt-2 line-clamp-4 font-gs text-[15px] leading-[1.22] font-semibold tracking-[-.01em] [overflow-wrap:anywhere]">
        {name}
      </div>
    </div>
  )
}

export function CardBody({ item }: { item: Item }) {
  const aspectRatio = clampAspectRatio(item.aspectRatio)
  switch (item.kind) {
    case "link":
      return <LinkCard item={item} />
    case "image":
      return item.imageUrl ? (
        <CardImage src={item.imageUrl} aspectRatio={aspectRatio} />
      ) : (
        <div className="bg-[#e5e5ea]" style={{ aspectRatio: 1 }} />
      )
    case "video":
      return (
        <div className="relative">
          {item.imageUrl ? (
            <CardImage src={item.imageUrl} aspectRatio={aspectRatio} />
          ) : (
            <div className="bg-[#1c1c1e]" style={{ aspectRatio: 16 / 9 }} />
          )}
          <span className="absolute top-1/2 left-1/2 grid size-10 -translate-x-1/2 -translate-y-1/2 place-items-center rounded-full bg-white/30 backdrop-blur-[10px]">
            <PlayIcon width={13} height={15} />
          </span>
        </div>
      )
    case "note":
      return (
        <>
          <div className="bubble">
            <span className="line-clamp-6 whitespace-pre-line">{item.text}</span>
          </div>
          <MetaLine className="px-1 mt-1">Note · {savedLabel(item)}</MetaLine>
        </>
      )
    case "reminder":
      return (
        <div className="flex gap-2 p-[11px]">
          <span className="text-blue">
            <KindIcon name="reminder" />
          </span>
          <div className="min-w-0 flex-1">
            <div className="line-clamp-2 text-[13px] leading-[1.25] font-semibold [overflow-wrap:anywhere]">
              {item.title}
            </div>
            <span className="mt-[7px] inline-block max-w-full truncate rounded-[9px] bg-blue/10 px-2 py-[3px] align-top text-[11px] font-semibold text-blue">
              {item.when}
            </span>
          </div>
        </div>
      )
    case "voice":
      return (
        <div className="p-[11px]">
          <div className="flex items-center gap-[7px]">
            <span className="grid size-7 flex-none place-items-center rounded-full bg-blue">
              <PlayIcon width={10} height={11} />
            </span>
            <WaveBars count={14} played={4} height={24} />
          </div>
          {item.text && (
            <div className="mt-[7px] line-clamp-4 text-[12px] leading-[1.32] text-[#48484a] [overflow-wrap:anywhere]">
              “{item.text}”
            </div>
          )}
        </div>
      )
    case "location":
      return (
        <>
          <div className="map" style={{ aspectRatio: 1.6 }}>
            <span className="absolute top-[45%] left-1/2 size-6 -translate-x-1/2 -translate-y-1/2 rounded-full border-[3px] border-white bg-blue shadow-[0_2px_8px_rgba(0,0,0,.25)]" />
          </div>
          <div className="px-[11px] pt-2 pb-[11px]">
            <div className={cn("text-[13px] leading-[1.25] font-semibold", CLAMP_THREE)}>{item.title}</div>
          </div>
        </>
      )
    case "contact":
      return (
        <div className="flex items-center gap-[9px] p-[11px]">
          <span className="grid size-9 flex-none place-items-center rounded-full bg-gradient-to-b from-[#a5a9b2] to-[#858a94] text-[13px] font-semibold text-white">
            {item.initials}
          </span>
          <div className="min-w-0 flex-1">
            <div className="truncate text-[13px] leading-[1.25] font-semibold">{item.title}</div>
          </div>
        </div>
      )
    case "file":
      return (
        <div className="flex items-center gap-[9px] p-[11px]">
          <span className="relative h-10 w-8 flex-none rounded-[5px] bg-white shadow-[0_0_0_.5px_rgba(0,0,0,.15)]">
            <b className="absolute bottom-1.5 -left-[3px] max-w-9 truncate rounded-[3px] bg-[#e5483a] px-1 py-px text-[8px] font-bold text-white">
              {fileExtension(item.title)}
            </b>
          </span>
          <div className="min-w-0 flex-1">
            <div className="line-clamp-2 text-[13px] leading-[1.25] font-semibold [overflow-wrap:anywhere]">
              {item.title}
            </div>
          </div>
        </div>
      )
  }
}
