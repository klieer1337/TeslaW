# Contributing to Winter Roads

[Русский](CONTRIBUTING.md) · [README](README.md) · [documentation](docs/README.md)

Winter Roads is an experimental Rust game build for Windows x64. Small fixes can
be proposed as pull requests. For larger changes, open an issue first with the
user scenario and the expected result.

## Before you start

Install Git, the stable Rust toolchain from `rust-toolchain.toml`, MSVC Build
Tools, the Windows SDK, and a graphics driver with DirectX 12 support. Cargo will
download dependencies on the first run.

```powershell
git clone https://github.com/klieer1337/TeslaW.git
Set-Location TeslaW
cargo check --workspace --locked
```

The build uses the checked-in assets under `assets/`. The `captures/` directory
contains local visual-test output and stays out of Git. Selected README captures
live under `docs/assets/`.

## Workflow

1. Create a focused branch from `main`.
2. Locate the relevant crate or module and preserve existing user settings and
   local files.
3. Keep the change narrow. Add a focused test or a reproducible check for new
   behavior.
4. Update the documentation when controls, graphics, assets, or game behavior
   change.
5. Run the checks below and include their result in the pull request.

## Required checks

```powershell
cargo fmt --all -- --check
cargo check --workspace --locked
cargo test --workspace --locked --release
cargo clippy --workspace --all-targets --locked -- -D warnings
```

For renderer or UI changes, also run the smoke check and attach captures from
`captures/` to the pull request.

```powershell
cargo run --release --locked -- --smoke --hidden
cargo run --release --locked -- --bench --hidden
```

## Code and asset rules

- Keep the workspace boundaries between `engine-*` and `game/winter-roads`.
- Do not commit `target/`, `dist/`, `models/`, local `settings.json`, logs, or
  secrets.
- Do not add a model, texture, font, or sound without recording its author, URL,
  and license in `CREDITS.md`.
- Bevy ECS and wgpu are third-party project dependencies. When updating their
  versions, update `Cargo.toml`, `Cargo.lock`, and their role in `CREDITS.md`.
- Control changes must update the key table in `README.md` and the relevant file
  in `docs/`.
- Add localized UI text in Russian and English when a localized screen changes.

## Pull requests

Describe what changed, why it is needed, which commands were run, and how to
verify the result manually. UI changes should include at least one before or
after capture. Keep one pull request focused on one related task.

The repository owner merges reviewed pull requests after the checks pass.

## Security reports

Use public issues for ordinary bugs. Report security concerns using the process in
[SECURITY.md](SECURITY.md).
