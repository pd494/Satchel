import type { PageInfo } from "@/types"

const JSON_HEADERS = { "content-type": "application/json" }

export type PageResult =
  | { found: true; page: PageInfo }
  | { found: false }

export async function signIn(token: string): Promise<boolean> {
  try {
    const response = await fetch("/api/sign-in", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ token }),
    })
    return response.ok
  } catch {
    return false
  }
}

export async function loadPage(): Promise<PageResult> {
  try {
    const response = await fetch("/api/page", {
      headers: { accept: "application/json" },
      cache: "no-store",
    })
    if (!response.ok) return { found: false }
    const body = await response.json()
    return {
      found: true,
      page: { public: body.public === true, signed_in: body.signed_in === true },
    }
  } catch {
    return { found: false }
  }
}

export type VisibilityResult =
  | { status: "changed"; isPublic: boolean }
  | { status: "signed-out" }
  | { status: "failed" }

export async function saveVisibility(isPublic: boolean): Promise<VisibilityResult> {
  try {
    const response = await fetch("/api/visibility", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ public: isPublic }),
    })
    if (response.status === 401) return { status: "signed-out" }
    if (!response.ok) return { status: "failed" }
    const body = await response.json()
    return { status: "changed", isPublic: body.public === true }
  } catch {
    return { status: "failed" }
  }
}
