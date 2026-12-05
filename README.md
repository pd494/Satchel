# Satchel
Never forget anything

## Development

Requires [rustup](https://rustup.rs) and Node (for `npx wrangler`).

```sh
npx wrangler dev
curl http://localhost:8787/
```

## Desktop app

`src/desktop` is a Tauri app that opens a page in its own window. Pass a username or a sign-in link that Satchel texted:

```sh
cd src/desktop
cargo run -- "https://you.textsatchel.com/?token=..."
```

The window only shows Satchel pages. The system web view keeps the session cookie, as a browser does. On Linux, first install the packages that `.github/workflows/desktop.yml` installs.
