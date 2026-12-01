import type { ReactNode } from "react"

import { LockIcon } from "@/components/icons"

function Message({ head, rest }: { head: string; rest?: string }) {
  return (
    <div className="max-w-[340px] pt-3.5 text-center text-[14px] text-gray">
      <b className="mb-[5px] block font-gs text-[17px] font-semibold text-ink">{head}</b>
      {rest && ` ${rest}`}
    </div>
  )
}

function Shell({ children }: { children: ReactNode }) {
  return (
    <div className="absolute inset-0 z-5 flex flex-col items-center justify-center bg-white px-6 pt-[max(24px,var(--st))] pb-[max(24px,var(--sb))] text-center">
      <img className="block size-16 rounded-full object-cover" src="/avatar.png" alt="" />
      {children}
    </div>
  )
}

export function PrivateNotice({
  username,
  signInFailed,
}: {
  username: string
  signInFailed: boolean
}) {
  return (
    <Shell>
      <h1 className="mt-3.5 font-gs text-[28px] leading-[1.1] font-bold tracking-[-.035em] [overflow-wrap:anywhere]">
        {username}'s satchel
      </h1>
      <div className="mt-4 grid size-10 place-items-center rounded-full bg-tint text-gray">
        <LockIcon width={14} height={16} />
      </div>
      {signInFailed ? (
        <Message
          head="That sign-in link expired or was already used."
          rest="Text Satchel “send me my page” for a new one."
        />
      ) : (
        <Message
          head="This page is private."
          rest="Text Satchel “send me my page” to get a sign-in link."
        />
      )}
    </Shell>
  )
}

export function MissingNotice() {
  return (
    <Shell>
      <Message head="No satchel here." />
    </Shell>
  )
}
