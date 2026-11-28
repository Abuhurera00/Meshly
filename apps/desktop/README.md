# Meshly desktop

A native window and tray icon for Meshly, built with [Tauri 2](https://tauri.app).

- Runs the Meshly runtime in-process, or reuses one already started by the `meshly` CLI.
- Pairs its own window as a display automatically.
- Closing the window keeps Meshly running in the tray. **Add a screen…** in the tray
  menu shows a QR code for pairing a phone; **Quit Meshly** stops it.

## Build

Prerequisites: the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for
your OS (WebView2 on Windows, WebKitGTK on Linux), plus the web UI built once:

```sh
pnpm install
pnpm build                       # builds apps/web, embedded into the runtime
pnpm --filter @meshly/desktop tauri dev      # run
pnpm --filter @meshly/desktop build:desktop  # installers in src-tauri/target/release/bundle
```

`src-tauri` is its own Cargo workspace so the core workspace and its CI never
need WebView system libraries.
