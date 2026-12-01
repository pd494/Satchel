import { createContext, useCallback, useContext, useRef, useState, type ReactNode } from "react"
import { createPortal } from "react-dom"

import { cn } from "@/lib/utils"

const ToastContext = createContext<(message: string) => void>(() => {})

export function useToast() {
  return useContext(ToastContext)
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [message, setMessage] = useState("")
  const [visible, setVisible] = useState(false)
  const hideTimer = useRef<number | undefined>(undefined)

  const showToast = useCallback((next: string) => {
    setMessage(next)
    setVisible(true)
    window.clearTimeout(hideTimer.current)
    hideTimer.current = window.setTimeout(() => setVisible(false), 2200)
  }, [])

  return (
    <ToastContext value={showToast}>
      {children}
      {createPortal(
        <div
          role="status"
          className={cn(
            "pointer-events-none fixed bottom-[calc(34px+var(--sb))] left-1/2 z-45 -translate-x-1/2 rounded-[20px] bg-[rgba(30,30,30,.86)] px-4 py-2.5 text-[13.5px] font-medium whitespace-nowrap text-white backdrop-blur-[20px]",
            "desk:bottom-[22px] desk:rounded-[18px] desk:px-3.5 desk:py-2 desk:text-[12.5px]",
            visible
              ? "translate-y-0 opacity-100 transition-[translate,opacity] duration-[400ms,200ms] ease-spring"
              : "translate-y-[30px] opacity-0 transition-[translate,opacity] duration-[200ms,150ms] ease-out desk:translate-y-6",
          )}
        >
          {message}
        </div>,
        document.body,
      )}
    </ToastContext>
  )
}
