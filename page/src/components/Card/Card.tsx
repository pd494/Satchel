import { clsx } from "clsx"

import { KindIcon } from "@/components/KindIcon/KindIcon"
import { PlaceMap } from "@/components/PlaceMap/PlaceMap"
import type { Saved } from "@/model/saved"

export function Card({ item }: { item: Saved }) {
  if (item.kind === "note") {
    return (
      <p className="bubble">
        <span className="line-clamp-6 whitespace-pre-line">{item.text}</span>
      </p>
    )
  }
  return (
    <div className="overflow-hidden rounded-[18px] bg-tint shadow-[0_0_0_.5px_rgba(0,0,0,.05)] desk:rounded-[14px]">
      {item.imageUrl ? (
        <img
          className="block w-full bg-[#e5e5ea] object-cover"
          src={item.imageUrl}
          style={{ aspectRatio: item.aspectRatio }}
          loading="lazy"
          alt=""
        />
      ) : null}
      {item.kind === "location" ? <PlaceMap /> : null}
      {item.kind === "image" ? null : <Caption item={item} />}
    </div>
  )
}

function Caption({ item }: { item: Saved }) {
  const detail = item.when ?? item.source
  return (
    <div className="flex gap-2 p-[11px] text-[13px] leading-4">
      {item.kind === "link" || item.kind === "location" ? null : <KindIcon kind={item.kind} />}
      <div className="min-w-0 flex-1">
        <p className={clsx("[overflow-wrap:anywhere]", item.text ? "line-clamp-6" : "line-clamp-3 font-semibold")}>
          {item.title ?? item.text ?? item.kindName}
        </p>
        {detail ? <p className="mt-[3px] truncate text-[11.5px] text-gray">{detail}</p> : null}
      </div>
    </div>
  )
}
