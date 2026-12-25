export class Shot {
  constructor(host) {
    this.host = host
    this.frame = document.createElement("iframe")
    this.frame.src = `/board/?seed=${host.dataset.seed}`
    this.frame.title = "A sample Satchel page"
    this.frame.tabIndex = -1
    this.frame.loading = "lazy"
    host.append(this.frame)
    this.fit()
    new ResizeObserver(() => this.fit()).observe(host)
    this.frame.addEventListener("load", () => this.dress())
  }

  fit() {
    const width = Number(this.host.dataset.width) && this.host.clientWidth >= 500 ? Number(this.host.dataset.width) : 420
    const scale = this.host.clientWidth / width
    this.frame.style.width = `${width}px`
    this.frame.style.height = `${this.host.clientHeight / scale}px`
    this.frame.style.transform = `scale(${scale})`
  }

  dress() {
    const page = this.frame.contentDocument
    if ("bare" in this.host.dataset) {
      const style = page.createElement("style")
      style.textContent = "main > header, main > nav { display: none } main { padding-top: 12px }"
      page.head.append(style)
    }
    if (this.host.dataset.open) this.open(this.host.dataset.open)
  }

  async open(title) {
    for (let tries = 0; tries < 50; tries++) {
      const card = [...this.frame.contentDocument.querySelectorAll("button[data-index]")].find((card) => card.textContent.includes(title))
      if (card) {
        card.click()
        await new Promise((resolve) => setTimeout(resolve, 100))
        return this.frame.contentDocument.activeElement.blur()
      }
      await new Promise((resolve) => setTimeout(resolve, 100))
    }
  }
}
