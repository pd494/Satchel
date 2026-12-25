import { Phone } from "./phone.js"

const nextFrame = () => new Promise((resolve) => setTimeout(resolve, 34))

export class Flight {
  static async land(bubble, board, name, text) {
    board.add(name)
    let card = null
    for (let tries = 0; !card && tries < 12; tries++) {
      await nextFrame()
      card = board.card(text)
    }
    if (!card || Phone.still) return
    card.classList.add("landing")
    await nextFrame()
    const end = board.boxOf(card)
    const { ghost, start } = Flight.lift(bubble)
    const grow = end.width / start.width
    const middle = `translate(${(end.left - start.left) * 0.5}px, ${(end.top - start.top) * 0.5 - 80}px) scale(${Math.max(1.12, (1 + grow) / 2)}) rotate(-4deg)`
    const flight = ghost.animate(
      [
        { transform: "none", opacity: 1 },
        { transform: middle, opacity: 1, offset: 0.5 },
        { transform: `translate(${end.left - start.left}px, ${end.top - start.top}px) scale(${grow})`, opacity: 1, offset: 0.92 },
        { transform: `translate(${end.left - start.left}px, ${end.top - start.top}px) scale(${grow})`, opacity: 0 },
      ],
      { duration: 1150, easing: "cubic-bezier(.65,0,.2,1)", fill: "forwards" },
    )
    setTimeout(() => card.classList.remove("landing"), 950)
    await flight.finished
    ghost.remove()
  }

  static lift(bubble) {
    const box = bubble.getBoundingClientRect()
    const scale = box.width / bubble.offsetWidth
    const ghost = document.createElement("div")
    ghost.className = "flying"
    const copy = bubble.cloneNode(true)
    copy.querySelector(".tapback")?.remove()
    copy.classList.remove("tail")
    copy.style.cssText = `width:${bubble.offsetWidth}px;max-width:none;transform-origin:0 0;transform:scale(${scale})`
    const side = document.createElement("div")
    side.className = "sent ui-copy"
    side.style.cssText = `width:${box.width}px;height:${box.height}px;font-family:var(--sf)`
    side.append(copy)
    ghost.append(side)
    ghost.style.left = `${box.left + scrollX}px`
    ghost.style.top = `${box.top + scrollY}px`
    document.body.append(ghost)
    return { ghost, start: { left: box.left + scrollX, top: box.top + scrollY, width: box.width } }
  }
}
