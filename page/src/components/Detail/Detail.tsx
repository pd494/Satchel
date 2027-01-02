import { useMutation } from "@tanstack/react-query"
import { clsx } from "clsx"
import { useState } from "react"
import { toast } from "sonner"

import { PlaceMap } from "@/components/PlaceMap/PlaceMap"
import { Queries } from "@/model/queries"
import type { Saved } from "@/model/saved"

const DELETION_TOASTS = {
  deleted: "Deleted",
  missing: "Already deleted",
  "signed-out": "Sign in to delete",
} as const

export function Detail({ item, canDelete }: { item: Saved; canDelete: boolean }) {
  const [confirming, setConfirming] = useState(false)
  const deletion = useMutation(Queries.delete)

  function remove() {
    if (!confirming) return setConfirming(true)
    deletion.mutate(item.id, {
      onSuccess: (result) => toast(DELETION_TOASTS[result]),
      onError: () => toast("Could not delete that. Try again."),
      onSettled: () => setConfirming(false),
    })
  }

  return (
    <article className="flex flex-col gap-3">
      {item.imageUrl ? (
        <img
          className="max-h-[300px] w-full rounded-[14px] bg-[#e5e5ea] object-contain"
          src={item.imageUrl}
          style={{ aspectRatio: item.aspectRatio }}
          alt=""
        />
      ) : null}
      {item.kind === "location" ? (
        <div className="overflow-hidden rounded-[14px]">
          <PlaceMap />
        </div>
      ) : null}
      {item.text ? (
        <p className={clsx("whitespace-pre-line", item.kind === "note" ? "bubble" : "text-[15px] leading-[1.4]")}>
          {item.text}
        </p>
      ) : null}
      <div className="[overflow-wrap:anywhere]">
        {item.title ? (
          <h2 className="font-gs text-[20px] leading-[1.2] font-semibold tracking-[-.02em]">{item.title}</h2>
        ) : null}
        <p className="flex text-[13px] whitespace-pre text-gray">
          {item.source ? <span className="truncate">{item.source}</span> : null}
          <span className="flex-none">
            {item.source ? " · " : null}
            {item.when ?? `Saved ${item.savedLabel}`}
          </span>
        </p>
      </div>
      {item.why ? <p className="text-[14px] leading-[1.4] [overflow-wrap:anywhere]">“{item.why}”</p> : null}
      {item.url ? (
        <a
          className="flex h-9 items-center justify-center rounded-[10px] bg-blue text-[14px] font-semibold text-white transition-transform duration-150 ease-soft active:scale-[.97]"
          href={item.url}
          target="_blank"
          rel="noopener noreferrer"
        >
          Open link
        </a>
      ) : null}
      {canDelete ? (
        <button
          className="flex h-9 w-full items-center justify-center rounded-[10px] bg-red/10 text-[14px] font-semibold text-red transition-transform duration-150 ease-soft active:scale-[.97] disabled:opacity-60"
          disabled={deletion.isPending}
          onClick={remove}
        >
          {confirming ? "Tap again to delete for good" : "Delete"}
        </button>
      ) : null}
    </article>
  )
}
