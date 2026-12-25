(() => {
  const day = 86400
  const now = Math.floor(Date.now() / 1000)
  const friday = new Date()
  friday.setDate(friday.getDate() + ((5 - friday.getDay() + 7) % 7 || 7))
  friday.setHours(18, 0, 0, 0)

  const row = (id, media, content, daysAgo, more = {}) => ({
    id, media, content,
    title: null, context: null, description: null, due_at: null, image_ratio: null,
    created_at: now - Math.round(daysAgo * day),
    ...more,
  })

  const rows = {
    ramen: row(1, "link", "https://menyakou.com", 290, { title: "Menya Kou, late-night ramen on 5th", image_ratio: 1.35, context: "dani says get the spicy miso" }),
    wifi: row(2, "note", "mom’s wifi is Lakehouse_5G, pw sunflower22", 3),
    apartment: row(3, "link", "https://maplecourtapts.com/2b", 5, { title: "2BR with balcony, Maple Court", image_ratio: 1.2, context: "no pool, but great light" }),
    stretch: row(4, "link", "https://youtube.com/watch", 9, { title: "10 min hip routine for lower back pain", image_ratio: 1.78 }),
    reminder: row(5, "note", "book the ramen place", 0, { due_at: Math.floor(friday / 1000) }),
    kyoto: row(6, "link", "https://slowroutes.co/kyoto", 12, { title: "Kyoto in four days, on foot", image_ratio: 0.86 }),
    lease: row(7, "file", "https://files/apartment-lease.pdf", 15),
    paint: row(8, "voice", "memo", 18, { title: "the hallway paint is called oat milk, eggshell finish" }),
    cafe: row(9, "location", "pin", 21, { title: "Sol Coffee, 14th St" }),
    coffee: row(10, "link", "https://solcoffee.co/guji", 22, { title: "Guji, light roast", image_ratio: 0.95 }),
    birthday: row(11, "note", "sam’s birthday is the 14th. wants the green lamp", 26),
    lamp: row(12, "link", "https://objetshop.co/dome", 27, { title: "Dome lamp, moss", image_ratio: 1 }),
    poster: row(13, "image", "photo", 30, { title: "Late Set poster", image_ratio: 0.8 }),
    door: row(14, "note", "cabin door code 8812", 34),
    stew: row(15, "link", "https://slowpot.co/short-rib", 38, { title: "Short rib, the lazy way", image_ratio: 1.3 }),
    gate: row(16, "note", "gate code at dani’s is 4471#", 41),
    locker: row(17, "note", "gym locker 27, combo 18-4-36", 44),
    flight: row(18, "note", "flight home is UA 512, lands 9:40pm", 2),
  }

  const seeds = {
    empty: [],
    some: ["apartment", "poster", "stretch", "birthday", "kyoto", "lamp", "cafe", "door", "coffee", "paint", "lease", "stew"],
    all: ["apartment", "wifi", "poster", "stretch", "ramen", "kyoto", "lamp", "birthday", "cafe", "coffee", "paint", "door", "lease", "stew"],
  }
  const asked = new URLSearchParams(location.search).get("seed") ?? "all"
  const seed = seeds[asked] ?? asked.split(",")

  let socket
  window.WebSocket = class {
    constructor() {
      socket = this
      setTimeout(() => this.push({ items: seed.map((name) => rows[name]) }), 0)
    }
    push(message) {
      this.onmessage?.({ data: JSON.stringify(message) })
    }
  }

  const answers = {
    "/api/page": () => ({ public: new URLSearchParams(location.search).has("guest"), signed_in: !new URLSearchParams(location.search).has("guest") }),
    "/api/visibility": (body) => ({ public: body.public }),
    "/api/delete": (body) => {
      setTimeout(() => socket.push({ removed: body.id }), 0)
      return { deletion: "deleted" }
    },
  }
  window.fetch = async (path, options) => Response.json(answers[path](options?.body ? JSON.parse(options.body) : null))

  window.satchelBoard = {
    add: (name) => socket.push({ item: { ...rows[name], created_at: now } }),
    show: (names) => socket.push({ items: names.map((name) => rows[name]) }),
  }

  addEventListener("click", (event) => {
    if (event.target.closest?.("a[target=_blank]")) event.preventDefault()
  }, true)

})()
