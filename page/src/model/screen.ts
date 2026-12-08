export class Screen {
  static readonly SHORTCUT_HINT = /Mac|iPhone|iPad/.test(navigator.userAgent) ? "⌘K" : "Ctrl K"

  static subscribe(notify: () => void) {
    addEventListener("resize", notify)
    return () => removeEventListener("resize", notify)
  }

  static columns() {
    if (innerWidth >= 1000) return 4
    if (innerWidth >= 700) return 3
    return 2
  }

  static focusOnShortcut(input: HTMLInputElement) {
    const focus = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault()
        input.select()
      }
    }
    document.addEventListener("keydown", focus)
    return () => document.removeEventListener("keydown", focus)
  }
}
