export class Page {
  static readonly USERNAME = location.hostname.split(".")[0] ?? ""
  static readonly TITLE = `${Page.USERNAME}'s satchel`
  static readonly LINK = location.host
}
