# Contributing to FetchStorm

Bug reports, fixes and small features are welcome. For a large change, open an issue first so we can agree on the approach.

## Set up

1. Install Rust (stable) with rustup.
2. On Ubuntu, install the build libraries:
   ```
   sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev \
     libssl-dev pkg-config libayatana-appindicator3-dev
   ```
3. Run `scripts/fetch-tools.sh`. It downloads yt-dlp, ffmpeg and ffprobe into `crates/app/tools/`.
4. Run `cargo run -p fetchstorm`.

The tool binaries are git-ignored. Do not commit them.

## Checks before a pull request

CI runs these on Ubuntu and Windows. Run them locally first.

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p fetchstorm
```

## Code rules

- No `unwrap()` or `expect()` outside tests. Return or handle the error.
- Comments explain why, not what.
- Add or update a test when behavior changes.
- No em dashes, en dashes, curly quotes or ellipsis characters in code, docs or comments. Use plain ASCII.
- `crates/core` holds the engine and has no UI code. `crates/app` holds the Dioxus UI.

## Branches and pull requests

1. Fork the repository and branch from `main`. Use a short name such as `fix-resume-after-crash`.
2. Keep one change per pull request.
3. Fill in the pull request template. Add before and after screenshots for UI changes.
4. Wait for CI to pass. Push fixes to the same branch.

## Commit messages

Use a short imperative subject, 72 characters or fewer. Add a body if the reason is not obvious.

```
Fix resume when the server drops the Range header

The engine restarted from zero. It now checks the status code
and falls back to a single connection.
```

## Reporting bugs

Open an issue with the bug report form. Include your OS, the FetchStorm version, how you installed it, and the steps to reproduce. Add the link that fails if you can share it.

Do not report security problems in public issues. See [SECURITY.md](SECURITY.md).

By contributing, you agree that your work is licensed under the [MIT License](LICENSE).
