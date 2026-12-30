# Releasing

Publishing to crates.io is manual. Pushing the version's tag then makes the
GitHub release from its changelog section.

## 1. Choose the version

Before `1.0`, a breaking change bumps the minor version and anything else the
patch version. These are breaking too:

- a new required method on a public trait
- calling an interface trait's methods in a new way
- rejecting a configuration that used to work

## 2. Open a release pull request

On a `release/X.Y.Z` branch:

1. Set `version` in `Cargo.toml`.
2. In `CHANGELOG.md`, add `## [X.Y.Z] - YYYY-MM-DD`, or give `[Unreleased]` that
   heading. Say first what kind of bump it is and why. Then list the changes under
   Added, Changed, Fixed and Packaging, with what users must do about breaking ones.
3. In `README.md`, update the version to depend on if the minor version changed,
   and check that the examples still match the API.
4. Run the checks:

   ```sh
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   cargo test --release
   RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
   rustup target add riscv32imac-unknown-none-elf
   cargo build --target riscv32imac-unknown-none-elf
   cargo build --target riscv32imac-unknown-none-elf --no-default-features
   cargo package --list
   cargo publish --dry-run
   ```

5. Try it on a real display.

## 3. Publish

Once it is merged, and with the changelog's date set to today:

```sh
git switch main && git pull
cargo publish
git tag vX.Y.Z
git push origin vX.Y.Z
```

Tag only after `cargo publish` succeeds. A published version cannot be replaced,
only yanked with `cargo yank --version X.Y.Z` and followed by a new one.

## 4. Check

- The `Release` workflow passed and the GitHub release has the right notes.
- The crate's pages on crates.io and docs.rs are right.
