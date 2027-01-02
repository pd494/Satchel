import { useMutation } from "@tanstack/react-query"
import { clsx } from "clsx"
import { Globe, Lock } from "lucide-react"
import { ToggleGroup } from "radix-ui"
import { useState } from "react"
import { toast } from "sonner"

import { Sheet } from "@/components/Sheet/Sheet"
import { Page } from "@/model/page"
import { Queries } from "@/model/queries"

const BUTTON_CLASS =
  "flex h-9 w-full items-center justify-center rounded-[10px] text-[14px] font-semibold transition-transform duration-150 ease-soft active:scale-[.97] disabled:opacity-60"
const CHOICE_CLASS =
  "relative flex flex-1 items-center justify-center gap-1.5 rounded-[8px] text-[14px] font-medium data-[state=on]:font-semibold"

export function Privacy({ desktop, isPublic }: { desktop: boolean; isPublic: boolean }) {
  const [open, setOpen] = useState(false)
  const visibility = useMutation(Queries.visibility)
  const signOut = useMutation(Queries.signOut)

  function choose(nextIsPublic: boolean) {
    if (nextIsPublic === isPublic) return
    visibility.mutate(nextIsPublic, {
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
      onSuccess: () => toast("Signed out. Text Satchel “send me my page” to get back in."),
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
        <div className="flex flex-col gap-3">
          <div>
            <h2 className="font-gs text-[20px] leading-[1.2] font-semibold tracking-[-.02em]">
              {isPublic ? "Anyone with the link can look" : "Only you can see this page"}
            </h2>
            <p className="truncate text-[13px] text-gray">{Page.LINK}</p>
          </div>
          <ToggleGroup.Root
            type="single"
            aria-label="Who can see this page"
            value={isPublic ? "public" : "private"}
            disabled={visibility.isPending}
            onValueChange={(choice) => {
              if (choice) choose(choice === "public")
            }}
            className="relative flex h-9 rounded-[10px] bg-[rgba(118,118,128,.12)] p-0.5"
          >
            <span
              className={clsx(
                "absolute inset-y-0.5 left-0.5 w-[calc(50%-2px)] rounded-[8px] bg-white shadow-[0_1px_2px_rgba(0,0,0,.14)] transition-transform duration-200 ease-soft",
                isPublic && "translate-x-full",
              )}
            />
            <ToggleGroup.Item value="private" className={CHOICE_CLASS}>
              <Lock size={13} aria-hidden />
              Private
            </ToggleGroup.Item>
            <ToggleGroup.Item value="public" className={CHOICE_CLASS}>
              <Globe size={14} aria-hidden />
              Public
            </ToggleGroup.Item>
          </ToggleGroup.Root>
          <button className={clsx(BUTTON_CLASS, "bg-blue text-white")} onClick={copyLink}>
            Copy link
          </button>
          <button className={clsx(BUTTON_CLASS, "bg-red/10 text-red")} disabled={signOut.isPending} onClick={leave}>
            Sign out on all devices
          </button>
        </div>
      </Sheet>
    </>
  )
}
