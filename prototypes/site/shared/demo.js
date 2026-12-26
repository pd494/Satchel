import { Board } from "./board.js"
import { Flight } from "./flight.js"
import { Phone } from "./phone.js"

export const BEFORE = ["door", "birthday", "apartment", "lamp", "stretch", "kyoto", "poster", "cafe", "coffee", "paint", "lease", "stew"]

const link = (id, title, domain) => ({ image: `/api/images/${id}`, title, domain })

const RAMEN = link(1, "Menya Kou, late-night ramen on 5th", "menyakou.com")
const LAMP = link(12, "Dome lamp, moss", "objetshop.co")

export class Demo {
  constructor({ phone, board, seed = "some", width = () => (innerWidth < 900 ? 720 : 960), land = Flight.land, saved = () => {} }) {
    this.phone = new Phone(phone)
    this.board = new Board(board, { seed, width })
    this.land = land
    this.saved = saved
  }

  async ask(question, answers, card, wait, query = "") {
    this.board.forget()
    await this.phone.type(question, wait)
    await wait(300)
    for (const answer of answers) await this.phone.reply(answer, wait)
    this.board.search(query)
    await this.board.find(...[card].flat())
  }

  async save(says, name, card, wait) {
    this.board.forget()
    const bubble = await this.phone.paste(says, wait)
    await wait(500)
    await this.land(bubble, this.board, name, card)
    this.phone.love(bubble)
    await this.board.find(card)
    this.saved()
  }

  async tour(wait) {
    this.phone.stamp("Today")
    await wait(900)
    await this.ask("what’s the cabin door code?", ["it’s 8812"], "cabin door", wait)
    await wait(2200)
    await this.save(RAMEN, "ramen", "Menya Kou", wait)
    await wait(2400)
    await this.ask("what did sam want for their birthday?", ["the green lamp. you saved this one", LAMP], ["sam’s birthday", "Dome lamp"], wait, "lamp")
    await wait(5000)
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
