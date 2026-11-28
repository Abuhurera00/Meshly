# Contributing to Meshly

Thanks for helping! Meshly is a Rust + TypeScript monorepo.

## Setup

```sh
pnpm install
pnpm build
cargo test --workspace
```

Run the runtime and the UI with hot reload:

```sh
cargo run -p meshly-cli -- serve
pnpm dev:web            # http://localhost:5173, proxies /api to :4750
```

Use `MESHLY_HOME=/tmp/Abuhurera00` to keep a development database away from your real one.

## Guidelines

- Keep the wire types in `crates/meshly-protocol` and `packages/protocol` in sync,
  and update `docs/protocol.md` with any API change.
- If you change what agents can do, update `skills/meshly/SKILL.md` and copy it to
  `integrations/claude-code/skills/meshly/SKILL.md`.
- Run `cargo fmt`, `cargo clippy --workspace --all-targets` and `pnpm typecheck` before opening a PR.
- Add tests: Rust unit tests next to the code, API tests in `crates/meshly-server/tests`.
- UI components come from shadcn/ui (`apps/web/src/components/ui`). Add new ones with
  `pnpm dlx shadcn@latest add <component>` from `apps/web`.

## Original work only

Contribute only code, assets and text you wrote yourself or that is under a
compatible open-source license, with attribution where it requires it.

## License

By contributing you agree that your contributions are dual licensed under MIT OR
Apache-2.0, as described in the README.
