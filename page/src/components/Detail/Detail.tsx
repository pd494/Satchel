import { Card } from "@/components/Card/Card"
import type { Saved } from "@/model/saved"

export function Detail({ item }: { item: Saved }) {
  return (
    <article className="flex flex-col gap-4 desk:flex-row desk:gap-5">
      <div className="desk:w-[300px] desk:flex-none">
        <Card item={item} />
      </div>
      <div className="min-w-0 flex-1">
        {item.title ? (
          <h2 className="font-gs text-[22px] leading-[1.15] font-semibold tracking-[-.02em] [overflow-wrap:anywhere]">
            {item.title}
          </h2>
        ) : null}
        <p className="mt-1 text-[13px] text-gray [overflow-wrap:anywhere]">
          {item.domain ?? item.kindName} · {item.when ?? `saved ${item.savedLabel}`}
        </p>
        {item.why ? (
          <section className="mt-3.5 rounded-[12px] border-[1.5px] border-dashed border-seam bg-white px-3 py-2.5">
            <h3 className="text-[10.5px] font-semibold tracking-[.06em] text-gray uppercase">Why you saved it</h3>
            <p className="mt-1 text-[14px] leading-[1.35] [overflow-wrap:anywhere]">“{item.why}”</p>
          </section>
        ) : null}
        {item.url ? (
          <a
            className="mt-3.5 flex h-9 items-center justify-center rounded-[10px] bg-blue text-[14px] font-semibold text-white transition-transform duration-150 ease-soft active:scale-[.97]"
            href={item.url}
            target="_blank"
            rel="noopener noreferrer"
          >
            Open link
          </a>
        ) : null}
      </div>
    </article>
  )
}
