import { mutationOptions, QueryClient, queryOptions } from "@tanstack/react-query"
import * as v from "valibot"

import { Api, type Access } from "@/model/api"
import { Saved } from "@/model/saved"

type LiveMessage = v.InferOutput<typeof Queries.MESSAGE>

export class Queries {
  static readonly client = new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: Infinity,
        refetchOnWindowFocus: false,
        retry: 6,
        retryDelay: (attempt) => Math.min(1_000 * 2 ** attempt, 30_000),
      },
    },
  })

  static readonly MESSAGE = v.union([
    v.object({ items: v.array(Saved.ROW) }),
    v.object({ item: Saved.ROW }),
    v.object({ removed: v.number() }),
  ])

  private static readonly signInFromLink = Api.signInFromLink()

  static readonly access = queryOptions({
    queryKey: ["access"],
    queryFn: async (): Promise<Access & { signInFailed: boolean }> => {
      const signInFailed = (await Queries.signInFromLink) === false
      return { ...(await Api.page()), signInFailed }
    },
  })

  static readonly items = queryOptions({
    queryKey: ["items"],
    queryFn: () =>
      new Promise<readonly Saved[]>((resolve, reject) => {
        const socket = Api.items()
        let opened = false
        socket.onmessage = (event) => {
          const message = v.parse(Queries.MESSAGE, JSON.parse(event.data))
          if ("items" in message && !opened) {
            opened = true
            return resolve(message.items.map((row) => new Saved(row, false)))
          }
          Queries.client.setQueryData(Queries.items.queryKey, (items) => Queries.apply(items ?? [], message))
        }
        socket.onclose = () => {
          if (opened) return void Queries.reconnect()
          void Queries.client.invalidateQueries({ queryKey: Queries.access.queryKey })
          reject(new Error("The page socket closed before it sent the saved items."))
        }
      }),
  })

  static readonly visibility = mutationOptions({
    mutationFn: Api.setVisibility,
    onSuccess: (change) => {
      Queries.client.setQueryData(Queries.access.queryKey, (access) => {
        if (!access) return access
        if (change.status === "signed-out") return { ...access, signedIn: false }
        return { ...access, isPublic: change.isPublic }
      })
    },
  })

  private static async reconnect() {
    const access = await Queries.client.fetchQuery({ ...Queries.access, staleTime: 0 })
    if (access.status === "found" && (access.isPublic || access.signedIn)) {
      await Queries.client.invalidateQueries({ queryKey: Queries.items.queryKey })
    }
  }

  private static apply(items: readonly Saved[], message: LiveMessage): readonly Saved[] {
    if ("items" in message) return message.items.map((row) => new Saved(row, false))
    if ("removed" in message) return items.filter((item) => item.id !== message.removed)
    const index = items.findIndex((item) => item.id === message.item.id)
    if (index === -1) return [new Saved(message.item, true), ...items]
    return items.with(index, new Saved(message.item, false))
  }
}
