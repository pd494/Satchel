import { Lock } from "lucide-react"

import { Page } from "@/model/page"

export function Notice({ locked, head, rest }: { locked: boolean; head: string; rest?: string }) {
  return (
    <main className="flex h-full flex-col items-center justify-center gap-4 bg-white px-6 text-center">
      <img className="size-16 rounded-full object-cover" src="/avatar.png" alt="" />
      {locked ? (
        <>
          <h1 className="font-gs text-[28px] leading-[1.1] font-bold tracking-[-.035em] [overflow-wrap:anywhere]">
            {Page.TITLE}
          </h1>
          <span className="grid size-10 place-items-center rounded-full bg-tint text-gray">
            <Lock size={15} aria-hidden />
          </span>
        </>
      ) : null}
      <p className="max-w-[340px] text-[14px] text-gray">
        <b className="mb-[5px] block font-gs text-[17px] font-semibold text-ink">{head}</b>
        {rest}
      </p>
    </main>
  )
}
