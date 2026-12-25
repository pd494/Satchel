const RING = ".found > div { outline: 4px solid #0b84fe; outline-offset: 3px } main:has(.found) button[data-index]:not(.found) { opacity: .3 } button[data-index] { transition: opacity .25s } .landing { opacity: 0 !important }"

export class Board {
  constructor(host, { width = 1040, seed = "some" } = {}) {
    host.classList.add("window")
    host.innerHTML = `<div class="window-bar"><i></i><i></i><i></i><span>maya.textsatchel.com</span></div>
      <div class="window-view"><iframe src="/board/?seed=${seed}" title="A sample Satchel page" tabindex="-1"></iframe></div>`
    this.host = host
    this.view = host.querySelector(".window-view")
    this.frame = host.querySelector("iframe")
    this.width = width
    this.fit()
    new ResizeObserver(() => this.fit()).observe(this.view)
    this.ready = this.load()
  }

  fit() {
    const pageWidth = typeof this.width === "function" ? this.width() : this.width
    this.scale = this.view.clientWidth / pageWidth
    this.frame.style.width = `${pageWidth}px`
    this.frame.style.height = `${this.view.clientHeight / this.scale}px`
    this.frame.style.transform = `scale(${this.scale})`
  }

  get page() {
    return this.frame.contentDocument
  }

  async load() {
    while (!this.page?.querySelector("main") || !this.frame.contentWindow.satchelBoard) {
      await new Promise((resolve) => setTimeout(resolve, 60))
    }
    const style = this.page.createElement("style")
    style.textContent = RING
    this.page.head.append(style)
  }

  add(name) {
    this.frame.contentWindow.satchelBoard.add(name)
  }

  show(names) {
    this.forget()
    this.frame.contentWindow.satchelBoard.show(names)
  }

  get scroller() {
    return this.page.querySelector("header ~ div")
  }

  forget() {
    this.scroller?.scrollTo({ top: 0 })
    for (const card of this.page.querySelectorAll(".found")) card.classList.remove("found")
  }

  card(text) {
    for (const card of this.page.querySelectorAll("button[data-index]")) {
      if (card.textContent.includes(text)) return card
    }
    return null
  }

  async find(text) {
    this.forget()
    for (let tries = 0; !this.scroller && tries < 30; tries++) await new Promise((resolve) => setTimeout(resolve, 50))
    let card = this.card(text)
    if (!card) this.scroller.scrollTo({ top: this.scroller.scrollHeight, behavior: "smooth" })
    for (let tries = 0; !card && tries < 30; tries++) {
      await new Promise((resolve) => setTimeout(resolve, 50))
      card = this.card(text)
    }
    if (!card) return
    card.classList.add("found")
    const box = card.getBoundingClientRect()
    const list = this.scroller.getBoundingClientRect()
    if (box.bottom <= list.bottom) return
    this.scroller.scrollBy({ top: box.top - list.top - (list.height - box.height) / 2, behavior: "smooth" })
  }

  boxOf(card) {
    const inside = card.getBoundingClientRect()
    const outside = this.frame.getBoundingClientRect()
    return {
      left: outside.left + scrollX + inside.left * this.scale,
      top: outside.top + scrollY + inside.top * this.scale,
      width: inside.width * this.scale,
      height: inside.height * this.scale,
    }
  }
}
