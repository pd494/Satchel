import * as v from "valibot"

export type Access =
  | { status: "found"; isPublic: boolean; signedIn: boolean; canView: boolean }
  | { status: "missing" }

type VisibilityChange = { status: "changed"; isPublic: boolean } | { status: "signed-out" }

export type Deletion = "deleted" | "missing" | "signed-out"

export class Api {
  private static readonly PAGE = v.object({ public: v.boolean(), signed_in: v.boolean() })
  private static readonly VISIBILITY = v.object({ public: v.boolean() })
  private static readonly DELETION = v.object({ deletion: v.picklist(["deleted", "missing"]) })

  private static readonly APP = v.object({ id: v.number(), name: v.string(), place: v.string(), connected_at: v.number() })
  private static readonly ACCESS_REQUEST = v.union([
    v.object({ name: v.string(), place: v.string(), deny_url: v.string() }),
    v.object({ error: v.string() }),
  ])

  static async page(): Promise<Access> {
    const response = await fetch("/api/page", { cache: "no-store" })
    if (response.status === 404) return { status: "missing" }
    const page = v.parse(Api.PAGE, await Api.json(response))
    return { status: "found", isPublic: page.public, signedIn: page.signed_in, canView: page.public || page.signed_in }
  }

  static async signInFromLink(): Promise<boolean | null> {
    const token = new URLSearchParams(location.search).get("token")
    if (token === null) return null
    history.replaceState(null, "", location.pathname)
    const response = await Api.post("/api/sign-in", { token }).catch(() => null)
    return response?.ok ?? false
  }

  static async setVisibility(isPublic: boolean): Promise<VisibilityChange> {
    const response = await Api.post("/api/visibility", { public: isPublic })
    if (response.status === 401) return { status: "signed-out" }
    const visibility = v.parse(Api.VISIBILITY, await Api.json(response))
    return { status: "changed", isPublic: visibility.public }
  }

  static async delete(id: number): Promise<Deletion> {
    const response = await Api.post("/api/delete", { id })
    if (response.status === 401) return "signed-out"
    return v.parse(Api.DELETION, await Api.json(response)).deletion
  }

  static async apps() {
    const response = await fetch("/api/apps", { cache: "no-store" })
    return v.parse(v.object({ apps: v.array(Api.APP) }), await Api.json(response)).apps
  }

  static async disconnectApp(id: number) {
    await Api.json(await Api.post("/api/apps/disconnect", { id }))
  }

  /** What the app that opened `/connect` asks for, or the error in its link. The link's query is its request. */
  static async accessRequest() {
    const response = await Api.post("/api/apps/request", Api.query())
    return v.parse(Api.ACCESS_REQUEST, response.status === 400 ? await response.json() : await Api.json(response))
  }

  /** Allows the app. Returns the URL that takes the user back to it. */
  static async allowApp() {
    const response = await Api.post("/api/apps/allow", Api.query())
    return v.parse(v.object({ url: v.string() }), await Api.json(response)).url
  }

  private static query() {
    return Object.fromEntries(new URLSearchParams(location.search))
  }

  static items() {
    const scheme = location.protocol === "https:" ? "wss" : "ws"
    return new WebSocket(`${scheme}://${location.host}/api/items`)
  }

  private static post(path: string, body: unknown) {
    return fetch(path, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
    })
  }

  private static async json(response: Response): Promise<unknown> {
    if (!response.ok) throw new Error(`${response.url} returned ${response.status}`)
    return response.json()
  }
}
