import { useMutation } from "@tanstack/react-query"
import { Check, Globe, Lock } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { CopyRow } from "@/components/Sheet/CopyRow"
import { Sheet } from "@/components/Sheet/Sheet"
import { GROUP_CLASS, HEADER_BUTTON_CLASS, HEADING_CLASS, NOTE_CLASS } from "@/components/Sheet/styles"
import { Page } from "@/model/page"
import { Queries } from "@/model/queries"

const CHOICES = [
  { isPublic: false, name: "Private", note: "Only you, with a sign-in link" },
  { isPublic: true, name: "Public", note: "Anyone with the link" },
] as const

export function Privacy({ desktop, isPublic }: { desktop: boolean; isPublic: boolean }) {
  const [open, setOpen] = useState(false)
  const visibility = useMutation(Queries.visibility)

  function choose(nextIsPublic: boolean) {
    if (nextIsPublic === isPublic) return
    visibility.mutate(nextIsPublic, {
      onSuccess: (change) => {
        if (change.status === "changed") toast(change.isPublic ? "Your page is public" : "Your page is private")
      },
      onError: () => toast("Could not change that. Try again."),
    })
  }

  return (
    <>
      <button
        className={HEADER_BUTTON_CLASS}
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
        <p className={NOTE_CLASS}>Visitors can look, but they cannot change anything.</p>
        <h3 className={HEADING_CLASS}>Your link</h3>
        <CopyRow text={Page.LINK} value={location.origin} />
      </Sheet>
    </>
  )
}
