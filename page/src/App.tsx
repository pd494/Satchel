import { useEffect, useRef, useState } from "react"

import { applyLiveMessage, loadPage, openLive, saveVisibility, signIn } from "@/api"
import { Board } from "@/components/Board"
import { MissingNotice, PrivateNotice } from "@/components/Notice"
import { useToast } from "@/components/Toast"
import type { Item } from "@/types"

type Phase =
  | { name: "loading" }
  | { name: "missing" }
  | { name: "ready"; isPublic: boolean; signedIn: boolean; signInFailed: boolean }

const USERNAME = location.hostname.split(".")[0] ?? ""
const FIRST_RETRY_MS = 1_000
const LAST_RETRY_MS = 30_000

async function signInFromLink() {
  const params = new URLSearchParams(location.search)
  const token = params.get("token")
  if (token === null) return false
  const signedIn = await signIn(token)
  params.delete("token")
  const rest = params.toString()
  history.replaceState(null, "", location.pathname + (rest ? `?${rest}` : "") + location.hash)
  return !signedIn
}

export function App() {
  const [phase, setPhase] = useState<Phase>({ name: "loading" })
  const [items, setItems] = useState<Item[]>([])
  const savingVisibility = useRef(false)
  const showToast = useToast()
  const canView = phase.name === "ready" && (phase.isPublic || phase.signedIn)

  useEffect(() => {
    async function start() {
      const signInFailed = await signInFromLink()
      const result = await loadPage()
      if (result.status !== "found") {
        setPhase({ name: "missing" })
        return
      }
      setPhase({
        name: "ready",
        isPublic: result.page.public,
        signedIn: result.page.signed_in,
        signInFailed,
      })
    }
    start()
  }, [])

  useEffect(() => {
    if (!canView) {
      setItems([])
      return
    }
    let socket: WebSocket | null = null
    let stopped = false
    let retryTimer: ReturnType<typeof setTimeout> | undefined
    let retryMs = FIRST_RETRY_MS

    function connect() {
      socket = openLive()
      socket.onmessage = (event) => {
        retryMs = FIRST_RETRY_MS
        setItems((current) => applyLiveMessage(current, JSON.parse(event.data)))
      }
      socket.onclose = () => {
        if (!stopped) retryLater()
      }
    }

    function retryLater() {
      retryTimer = setTimeout(checkAccess, retryMs)
      retryMs = Math.min(retryMs * 2, LAST_RETRY_MS)
    }

    async function checkAccess() {
      const result = await loadPage()
      if (stopped) return
      if (result.status === "failed") {
        retryLater()
        return
      }
      if (result.status === "missing") {
        setPhase({ name: "missing" })
        return
      }
      const { page } = result
      setPhase((current) =>
        current.name === "ready"
          ? { ...current, isPublic: page.public, signedIn: page.signed_in }
          : current,
      )
      if (page.public || page.signed_in) connect()
    }

    connect()
    return () => {
      stopped = true
      clearTimeout(retryTimer)
      socket?.close()
    }
  }, [canView])

  useEffect(() => {
    document.title = phase.name === "ready" ? `${USERNAME}'s satchel` : "Satchel"
  }, [phase.name])

  async function changeVisibility(next: boolean) {
    if (savingVisibility.current || phase.name !== "ready" || next === phase.isPublic) return
    savingVisibility.current = true
    const result = await saveVisibility(next)
    savingVisibility.current = false
    if (result.status === "signed-out") {
      setPhase((current) =>
        current.name === "ready" ? { ...current, signedIn: false, signInFailed: false } : current,
      )
    } else if (result.status === "failed") {
      showToast("Could not change that. Try again.")
    } else {
      setPhase((current) =>
        current.name === "ready" ? { ...current, isPublic: result.isPublic } : current,
      )
      showToast(result.isPublic ? "Your page is public" : "Your page is private")
    }
  }

  if (phase.name === "loading") return null
  if (phase.name === "missing") return <MissingNotice />
  if (canView) {
    return (
      <Board
        username={USERNAME}
        items={items}
        isPublic={phase.isPublic}
        signedIn={phase.signedIn}
        onVisibilityChange={changeVisibility}
      />
    )
  }
  return <PrivateNotice username={USERNAME} signInFailed={phase.signInFailed} />
}
