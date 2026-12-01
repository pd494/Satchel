import type { ComponentProps } from "react"

import { GlobeIcon, LockIcon } from "@/components/icons"

export function PrivacyPill({
  isPublic,
  ...props
}: { isPublic: boolean } & ComponentProps<"button">) {
  return (
    <button
      className="flex h-[30px] items-center gap-[5px] rounded-[15px] bg-tint px-3 text-[13px] font-semibold transition-transform duration-[160ms] ease-soft active:scale-[.97] desk:h-8 desk:gap-1.5 desk:rounded-lg desk:bg-[rgba(118,118,128,.1)] desk:transition-[background] desk:duration-200 desk:hover:bg-[rgba(118,118,128,.16)] desk:active:scale-100"
      {...props}
    >
      {isPublic ? <GlobeIcon /> : <LockIcon />}
      {isPublic ? "Public" : "Private"}
    </button>
  )
}
