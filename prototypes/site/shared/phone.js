export class Stopped extends Error {}

const HEART = '<svg viewBox="0 0 24 24"><path d="M12 21C5 15.5 2 12.200 2 8.300 2 5.300 4.300 3 7.200 3c1.900 0 3.700 1 4.800 2.700C13.100 4 14.900 3 16.800 3 19.700 3 22 5.300 22 8.300c0 3.900-3 7.200-10 12.700Z"/></svg>'

const SCREEN = `
  <div class="phone-screen"><div class="ui">
    <div class="sb"><span class="sb-time">9:41</span><span class="sb-icons">
      <svg width="19" height="12" viewBox="0 0 19 12"><rect y="8" width="3.2" height="4" rx="1"/><rect x="5" y="5.500" width="3.2" height="6.500" rx="1"/><rect x="10" y="3" width="3.2" height="9" rx="1"/><rect x="15" width="3.2" height="12" rx="1"/></svg>
      <svg width="17" height="12" viewBox="0 0 17 12"><path d="M8.500 2.300c2.400 0 4.600.9 6.200 2.500l1.200-1.200A10.400 10.400 0 0 0 8.500.6 10.400 10.400 0 0 0 1.100 3.600l1.200 1.200a8.700 8.700 0 0 1 6.200-2.500Zm0 3.400c1.500 0 2.800.6 3.800 1.500l1.200-1.200a7 7 0 0 0-10 0l1.200 1.200c1-.9 2.300-1.500 3.800-1.500Zm0 3.400c.6 0 1.100.2 1.500.6l-1.500 1.500L7 9.700c.4-.4.9-.6 1.500-.6Z"/></svg>
      <svg width="27" height="13" viewBox="0 0 27 13"><rect x=".5" y=".5" width="23" height="12" rx="3.800" fill="none" stroke="currentColor" opacity=".4"/><rect x="2.200" y="2.200" width="19.600" height="8.600" rx="2.400"/><path d="M25 4.500v4c.8-.3 1.400-1.100 1.400-2s-.6-1.700-1.400-2Z" opacity=".45"/></svg>
    </span></div>
    <div class="thread"><div class="thread-inner"></div></div>
    <div class="hd">
      <span class="glass hd-back"><svg width="12" height="20" viewBox="0 0 12 20"><path d="M10 2 2 10l8 8" fill="none" stroke="currentColor" stroke-width="2.600" stroke-linecap="round" stroke-linejoin="round"/></svg></span>
      <div class="hd-center"><span class="hd-avatar"><img src="/assets/satchel-avatar.png" alt=""></span><span class="glass hd-name">Satchel <svg width="6" height="10" viewBox="0 0 6 10"><path d="m1 1 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.600" stroke-linecap="round"/></svg></span></div>
      <span class="glass hd-video"><svg width="22" height="14" viewBox="0 0 22 14"><rect x="1" y="1" width="14" height="12" rx="3" fill="none" stroke="currentColor" stroke-width="1.800"/><path d="m15 5.500 5.200-3v9L15 8.500" fill="none" stroke="currentColor" stroke-width="1.800" stroke-linejoin="round"/></svg></span>
    </div>
    <div class="composer">
      <span class="glass cmp-plus"><svg width="16" height="16" viewBox="0 0 16 16"><path d="M8 2v12M2 8h12" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg></span>
      <div class="glass cmp-field"><span class="cmp-text"></span><span class="cmp-ph">iMessage</span>
        <span class="cmp-mic"><svg width="14" height="20" viewBox="0 0 14 20"><rect x="3.500" y="1" width="7" height="11.500" rx="3.500" fill="none" stroke="currentColor" stroke-width="1.800"/><path d="M1 9.500a6 6 0 0 0 12 0M7 15.500V19" fill="none" stroke="currentColor" stroke-width="1.800" stroke-linecap="round"/></svg></span>
        <span class="cmp-send"><svg width="14" height="16" viewBox="0 0 14 16"><path d="M7 14V2.500M2 7l5-5 5 5" fill="none" stroke="#fff" stroke-width="2.400" stroke-linecap="round" stroke-linejoin="round"/></svg></span>
      </div>
    </div>
    <span class="home-ind"></span>
  </div></div>
  <img class="phone-frame" src="/assets/iphone-17-pro-silver.png" alt="" draggable="false">`

export class Phone {
  static still = matchMedia("(prefers-reduced-motion: reduce)").matches

  constructor(host) {
    host.classList.add("phone")
    host.innerHTML = SCREEN
    this.host = host
    this.ui = host.querySelector(".ui")
    this.messages = host.querySelector(".thread-inner")
    this.draft = host.querySelector(".cmp-text")
    this.turn = 0
    this.instant = false
    const thread = this.messages.parentElement
    const screen = host.querySelector(".phone-screen")
    const fit = () => this.ui.style.setProperty("--s", screen.clientWidth / 402)
    fit()
    new ResizeObserver(fit).observe(screen)
    const showNewest = new ResizeObserver(() => { thread.scrollTop = thread.scrollHeight })
    showNewest.observe(thread)
    showNewest.observe(this.messages)
  }

  async play(scene) {
    const turn = ++this.turn
    this.clearDraft()
    this.messages.querySelector(".typing")?.closest(".msg").remove()
    try {
      await scene((ms) => this.wait(ms, turn))
      return true
    } catch (error) {
      if (error instanceof Stopped) return false
      throw error
    }
  }

  async wait(ms, turn = this.turn) {
    if (!this.instant && !Phone.still) await new Promise((resolve) => setTimeout(resolve, ms))
    if (turn !== this.turn) throw new Stopped()
  }

  clear() {
    this.messages.replaceChildren()
    this.clearDraft()
  }

  clearDraft() {
    this.draft.textContent = ""
    this.ui.classList.remove("has-text")
  }

  stamp(label) {
    const stamp = document.createElement("div")
    stamp.className = "stamp"
    stamp.innerHTML = `<b>${label}</b>`
    this.messages.append(stamp)
  }

  async type(text, wait) {
    if (!this.instant && !Phone.still) {
      this.ui.classList.add("has-text")
      for (const letter of text) {
        this.draft.textContent += letter
        await wait(26 + Math.random() * 30)
      }
      await wait(260)
    }
    this.clearDraft()
    return this.bubble("sent", text)
  }

  async paste(link, wait) {
    if (!this.instant && !Phone.still) {
      this.draft.textContent = link.domain
      this.ui.classList.add("has-text")
      await wait(520)
    }
    this.clearDraft()
    return this.bubble("sent", link)
  }

  async reply(content, wait) {
    const typing = this.bubble("recv", { typing: true })
    await wait(850)
    typing.closest(".msg").remove()
    return this.bubble("recv", content)
  }

  love(bubble) {
    bubble.closest(".msg").classList.add("reacted")
    bubble.insertAdjacentHTML("beforeend", `<span class="tapback" style="display:grid">${HEART}</span>`)
  }

  bubble(side, content) {
    const previous = this.messages.lastElementChild
    const row = document.createElement("div")
    row.className = `msg ${side} in`
    if (previous?.classList.contains(side)) previous.querySelector(".b").classList.remove("tail")
    else row.classList.add("first")
    const bubble = document.createElement("div")
    bubble.className = "b tail"
    if (content.typing) {
      bubble.classList.add("typing")
      bubble.innerHTML = "<span></span><span></span><span></span>"
    } else if (content.domain) {
      bubble.classList.add("link")
      bubble.innerHTML = `<div class="card"><img src="${content.image}" alt=""><div class="card-meta"><div class="card-title">${content.title}</div><div class="card-domain">${content.domain}</div></div></div>`
    } else {
      bubble.textContent = content
    }
    row.append(bubble)
    this.messages.append(row)
    return bubble
  }
}
