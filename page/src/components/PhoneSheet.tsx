import { createContext, useContext, useEffect, type ReactNode } from "react"

import { Drawer, DrawerContent } from "@/components/ui/drawer"

export type SheetScale = {
  setSheeted: (sheeted: boolean) => void
  setDragProgress: (progress: number | null) => void
}

export const SheetScaleContext = createContext<SheetScale>({
  setSheeted: () => {},
  setDragProgress: () => {},
})

export function PhoneSheet({
  open,
  onOpenChange,
  children,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  children: ReactNode
}) {
  const { setSheeted, setDragProgress } = useContext(SheetScaleContext)

  useEffect(() => {
    setSheeted(open)
    return () => setSheeted(false)
  }, [open, setSheeted])

  return (
    <Drawer
      open={open}
      onOpenChange={onOpenChange}
      onDrag={(_, progress) => setDragProgress(progress)}
      onRelease={() => setDragProgress(null)}
    >
      <DrawerContent>{children}</DrawerContent>
    </Drawer>
  )
}
