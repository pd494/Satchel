export class Columns {
  private static readonly ROWS_TO_BALANCE = 4

  private constructor(
    readonly spots: readonly { column: number; top: number }[],
    readonly height: number,
  ) {}

  static arrange(heights: readonly number[], count: number, gap: number) {
    const bottoms = Array<number>(count).fill(0)
    const columns = heights.map((height) => {
      const shortest = bottoms.indexOf(Math.min(...bottoms))
      bottoms[shortest]! += height + gap
      return shortest
    })
    Columns.evenOut(columns, bottoms, heights, gap)

    const tops = Array<number>(count).fill(0)
    const spots = heights.map((height, index) => {
      const column = columns[index]!
      const top = tops[column]!
      tops[column] = top + height + gap
      return { column, top }
    })
    return new Columns(spots, Math.max(0, ...tops.map((top) => top - gap)))
  }

  private static evenOut(columns: number[], bottoms: number[], heights: readonly number[], gap: number) {
    const count = bottoms.length
    const first = Math.max(count, heights.length - count * Columns.ROWS_TO_BALANCE)
    while (true) {
      let best = { gain: 1, shift: 0, card: -1, other: -1, from: 0, to: 0 }
      const consider = (card: number, other: number, to: number, shift: number) => {
        const from = columns[card]!
        const gain = shift * (bottoms[from]! - bottoms[to]! - shift)
        if (from !== to && gain > best.gain) best = { gain, shift, card, other, from, to }
      }
      for (let card = first; card < heights.length; card++) {
        for (let to = 0; to < count; to++) consider(card, -1, to, heights[card]! + gap)
        for (let other = card + 1; other < heights.length; other++) {
          consider(card, other, columns[other]!, heights[card]! - heights[other]!)
        }
      }
      if (best.card === -1) return
      bottoms[best.from]! -= best.shift
      bottoms[best.to]! += best.shift
      columns[best.card] = best.to
      if (best.other !== -1) columns[best.other] = best.from
    }
  }
}
