import type { ComponentProps } from "react"
import { ToggleGroup as ToggleGroupPrimitive } from "radix-ui"

import { cn } from "@/lib/utils"

function ToggleGroup({
  className,
  ...props
}: ComponentProps<typeof ToggleGroupPrimitive.Root>) {
  return (
    <ToggleGroupPrimitive.Root
      className={cn(
        "mx-[10px] mb-[6px] flex rounded-[9px] bg-[rgba(118,118,128,.12)] p-[2px]",
        "desk:mx-1 desk:mb-[5px] desk:rounded-[7px]",
        className,
      )}
      {...props}
    />
  )
}

function ToggleGroupItem({
  className,
  ...props
}: ComponentProps<typeof ToggleGroupPrimitive.Item>) {
  return (
    <ToggleGroupPrimitive.Item
      className={cn(
        "h-[30px] flex-1 rounded-[7px] text-[12.5px] font-medium text-ink transition-[background,box-shadow] duration-150 outline-none",
        "data-[state=on]:bg-white data-[state=on]:font-semibold data-[state=on]:shadow-[0_1px_3px_rgba(0,0,0,.12),0_0_0_.5px_rgba(0,0,0,.04)]",
        "desk:h-6 desk:rounded-[5px] desk:text-[11.5px] desk:data-[state=on]:shadow-[0_1px_2px_rgba(0,0,0,.14),0_0_0_.5px_rgba(0,0,0,.05)]",
        className,
      )}
      {...props}
    />
  )
}

export { ToggleGroup, ToggleGroupItem }
