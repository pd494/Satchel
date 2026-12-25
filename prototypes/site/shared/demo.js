import { Board } from "./board.js"
import { Flight } from "./flight.js"
import { Phone } from "./phone.js"

export const BEFORE = ["apartment", "poster", "stretch", "birthday", "kyoto", "lamp", "cafe", "door", "coffee", "paint", "lease", "stew"]

const link = (id, title, domain) => ({ image: `/api/images/${id}`, title, domain })

const SAVES = {
  ramen: { says: link(1, "Menya Kou, late-night ramen on 5th", "menyakou.com"), card: "Menya Kou" },
  wifi: { says: "mom’s wifi is Lakehouse_5G, pw sunflower22", card: "Lakehouse" },
  reminder: { says: "remind me to book it friday at 6pm", card: "book the ramen" },
}

export class Demo {
  constructor({ phone, board, seed = "some", width = () => (innerWidth < 900 ? 720 : 1040), land = Flight.land }) {
    this.phone = new Phone(phone)
    this.board = new Board(board, { seed, width })
    this.land = land
  }

  async save(name, wait) {
    const { says, card } = SAVES[name]
    const bubble = says.domain ? await this.phone.paste(says, wait) : await this.phone.type(says, wait)
    await wait(420)
    await this.land(bubble, this.board, name, card)
    await wait(120)
    this.phone.love(bubble)
  }

  async ask(wait) {
    await this.phone.type("what was that ramen place?", wait)
    await wait(300)
    await this.phone.reply(SAVES.ramen.says, wait)
    await this.board.find(SAVES.ramen.card)
  }

  async remind(wait) {
    const { says, card } = SAVES.reminder
    const bubble = await this.phone.type(says, wait)
    await wait(300)
    await this.land(bubble, this.board, "reminder", card)
    await this.phone.reply("got it, I’ll ping you friday at 6:00 pm PT", wait)
  }

  async tour(wait) {
    this.phone.stamp("Today")
    await wait(900)
    await this.save("ramen", wait)
    await wait(1100)
    await this.save("wifi", wait)
    await wait(1300)
    await this.ask(wait)
    await wait(2200)
    this.board.forget()
    await this.remind(wait)
    await wait(6000)
  }

  loopWhileVisible(stage, { before = BEFORE, story = (wait) => this.tour(wait) } = {}) {
    let running = false
    new IntersectionObserver(async ([entry]) => {
      if (!entry.isIntersecting) {
        running = false
        this.phone.turn++
        return
      }
      if (running) return
      running = true
      await this.board.ready
      while (running) {
        this.phone.clear()
        this.board.show(before)
        const finished = await this.phone.play(story)
        if (!finished || Phone.still) return
      }
    }, { threshold: 0.3 }).observe(stage)
  }
}
