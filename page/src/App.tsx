import { useEffect, useRef, useState } from "react"

import { loadPage, saveVisibility, signIn } from "@/api"
import { Board } from "@/components/Board"
import { MissingNotice, PrivateNotice } from "@/components/Notice"
import { useToast } from "@/components/Toast"
import type { Item } from "@/types"

type Phase =
  | { name: "loading" }
  | { name: "missing" }
  | { name: "ready"; isPublic: boolean; signedIn: boolean; signInFailed: boolean }

const USERNAME = location.hostname.split(".")[0] ?? ""
const ITEMS: Item[] = []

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
  const savingVisibility = useRef(false)
  const showToast = useToast()

  useEffect(() => {
    async function start() {
      const signInFailed = await signInFromLink()
      const result = await loadPage()
      if (!result.found) {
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
  if (phase.isPublic || phase.signedIn) {
    return (
      <Board
        username={USERNAME}
        items={ITEMS}
        isPublic={phase.isPublic}
        signedIn={phase.signedIn}
        onVisibilityChange={changeVisibility}
      />
    )
  }
  return <PrivateNotice username={USERNAME} signInFailed={phase.signInFailed} />
}
