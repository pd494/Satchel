import { useEffect, useMemo, useState, type CSSProperties } from "react"

import { PhoneSheet, SheetScaleContext } from "@/components/PhoneSheet"
import { PrivacyPopoverBody, PrivacySheetBody } from "@/components/PrivacyPanel"
import { PrivacyPill } from "@/components/PrivacyPill"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { useDesktop } from "@/hooks/use-media-query"
import { cn } from "@/lib/utils"

export function Board({
  username,
  isPublic,
  signedIn,
  onVisibilityChange,
}: {
  username: string
  isPublic: boolean
  signedIn: boolean
  onVisibilityChange: (isPublic: boolean) => void
}) {
  const desktop = useDesktop()
  const [privacyOpen, setPrivacyOpen] = useState(false)
  const [sheeted, setSheeted] = useState(false)
  const [dragProgress, setDragProgress] = useState<number | null>(null)
  const [layoutDesktop, setLayoutDesktop] = useState(desktop)

  if (layoutDesktop !== desktop) {
    setLayoutDesktop(desktop)
    setPrivacyOpen(false)
  }

  const sheetScale = useMemo(() => ({ setSheeted, setDragProgress }), [])

  useEffect(() => {
    if (!signedIn) setPrivacyOpen(false)
  }, [signedIn])

  const progress = dragProgress ?? (sheeted && !desktop ? 0 : 1)
  const wrapStyle: CSSProperties =
    progress === 1
      ? {}
      : {
          transform: `translateY(${54 * (1 - progress)}px) scale(${0.92 + 0.08 * progress})`,
          borderRadius: 16 * (1 - progress),
        }

  const title = `${username}'s satchel`

  return (
    <SheetScaleContext value={sheetScale}>
      <div className="absolute inset-0 overflow-hidden">
        <div
          className={cn(
            "absolute inset-0 origin-[50%_0] overflow-y-auto bg-white transition-[transform,border-radius] duration-[420ms] ease-sheet",
            dragProgress !== null && "transition-none",
          )}
          style={wrapStyle}
        >
          {!desktop && (
            <div className="pt-[calc(var(--st)+14px)] pr-[max(16px,var(--sr))] pb-9 pl-[max(16px,var(--sl))]">
              <div className="flex items-center justify-between">
                <img className="block size-8 rounded-full object-cover" src="/avatar.png" alt="" />
                {signedIn && <PrivacyPill isPublic={isPublic} onClick={() => setPrivacyOpen(true)} />}
              </div>
              <h1 className="mt-2 font-gs text-[32px] leading-[1.05] font-bold tracking-[-.035em] [overflow-wrap:anywhere]">
                {title}
              </h1>
            </div>
          )}
          {desktop && (
            <div className="flex items-center justify-between gap-2 px-[max(24px,calc((100%_-_1352px)/2))] pt-[18px] pb-3.5">
              <div className="flex min-w-0 items-center gap-3">
                <img className="size-[34px] flex-none rounded-full object-cover" src="/avatar.png" alt="" />
                <h1 className="m-0 truncate font-gs text-[26px] leading-none font-bold tracking-[-.03em] whitespace-nowrap">
                  {title}
                </h1>
              </div>
              {signedIn && (
                <Popover open={privacyOpen} onOpenChange={setPrivacyOpen} modal>
                  <PopoverTrigger asChild>
                    <PrivacyPill isPublic={isPublic} />
                  </PopoverTrigger>
                  <PopoverContent>
                    <PrivacyPopoverBody isPublic={isPublic} onChange={onVisibilityChange} />
                  </PopoverContent>
                </Popover>
              )}
            </div>
          )}
          <div className="px-[30px] py-[60px] text-center text-[14px] text-gray desk:py-20">
            <b className="mb-[5px] block font-gs text-[17px] font-semibold text-ink">Nothing saved yet</b>
            Text Satchel a link, photo, or note, and it shows up here.
          </div>
        </div>
      </div>
      {!desktop && signedIn && (
        <PhoneSheet open={privacyOpen} onOpenChange={setPrivacyOpen}>
          <PrivacySheetBody isPublic={isPublic} onChange={onVisibilityChange} />
        </PhoneSheet>
      )}
    </SheetScaleContext>
  )
}
