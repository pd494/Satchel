import { useMutation } from "@tanstack/react-query"
import { Check, Globe, Link, Lock } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { Sheet } from "@/components/Sheet/Sheet"
import { Page } from "@/model/page"
import { Queries } from "@/model/queries"

const CHOICES = [
  { isPublic: false, name: "Private", note: "Only you, with a sign-in link" },
  { isPublic: true, name: "Public", note: "Anyone with the link" },
] as const

const GROUP_CLASS = "overflow-hidden rounded-[13px] bg-white"
const HEADING_CLASS = "mx-4 mt-5 mb-[7px] text-[11.5px] tracking-[.04em] text-gray uppercase"

export function Privacy({ desktop, isPublic }: { desktop: boolean; isPublic: boolean }) {
  const [open, setOpen] = useState(false)
  const visibility = useMutation(Queries.visibility)
  const signOut = useMutation(Queries.signOut)

  function choose(nextIsPublic: boolean) {
    if (nextIsPublic === isPublic) return
    visibility.mutate(nextIsPublic, {
      onSuccess: (change) => {
        if (change.status === "changed") toast(change.isPublic ? "Your page is public" : "Your page is private")
      },
      onError: () => toast("Could not change that. Try again."),
    })
  }

  function copyLink() {
    navigator.clipboard.writeText(location.origin).then(
      () => toast("Link copied"),
      () => toast("Could not copy the link"),
    )
  }

  function leave() {
    signOut.mutate(undefined, {
      onSuccess: () => toast("Signed out"),
      onError: () => toast("Could not sign you out. Try again."),
    })
  }

  return (
    <>
      <button
        className="flex h-8 items-center gap-1.5 rounded-lg bg-[rgba(118,118,128,.12)] px-3 text-[13px] font-semibold transition-transform duration-150 ease-soft active:scale-[.97]"
        onClick={() => setOpen(true)}
      >
        {isPublic ? <Globe size={14} aria-hidden /> : <Lock size={13} aria-hidden />}
        {isPublic ? "Public" : "Private"}
      </button>
      <Sheet desktop={desktop} open={open} onOpenChange={setOpen} title="Privacy">
        <h3 className={HEADING_CLASS}>Who can see your satchel</h3>
        <div className={GROUP_CLASS}>
          {CHOICES.map((choice) => (
            <button
              key={choice.name}
              className="flex w-full items-center gap-2.5 border-b-[.5px] border-[#c6c6c8] px-[13px] py-[11px] text-left last:border-0 disabled:opacity-60"
              disabled={visibility.isPending}
              onClick={() => choose(choice.isPublic)}
            >
              <span className="flex-1">
                <b className="block text-[15px] font-medium">{choice.name}</b>
                <small className="block text-[12.5px] text-gray">{choice.note}</small>
              </span>
              {choice.isPublic === isPublic ? <Check size={16} className="text-blue" aria-hidden /> : null}
            </button>
          ))}
        </div>
        <p className="mx-4 mt-[7px] text-[12px] text-gray">Visitors can look, but they cannot change anything.</p>
        <h3 className={HEADING_CLASS}>Your link</h3>
        <div className={`${GROUP_CLASS} flex h-11 items-center gap-[11px] px-[13px] text-[15px]`}>
          <Link size={17} className="text-gray" aria-hidden />
          <span className="min-w-0 flex-1 truncate">{Page.LINK}</span>
          <button className="rounded-[13px] bg-blue/12 px-3 py-[5px] text-[13px] font-semibold text-blue" onClick={copyLink}>
            Copy
          </button>
        </div>
        <div className={`${GROUP_CLASS} mt-7`}>
          <button
            className="h-11 w-full px-[13px] text-left text-[15px] text-red active:bg-red/10 disabled:opacity-60"
            disabled={signOut.isPending}
            onClick={leave}
          >
            Sign out on all devices
          </button>
        </div>
        <p className="mx-4 mt-[7px] text-[12px] text-gray">To sign back in, text Satchel “send me my page”.</p>
      </Sheet>
    </>
  )
}
