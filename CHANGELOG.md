# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `Buffered` and `DoubleBuffered` implement `ReadbackTarget` from
  `embedded-graphics-readback`, reading pixels back from the framebuffer.
- License texts.

### Changed

- **Breaking:** `St77916Color` has a new required method, `decode`, the inverse
  of `encode`.
- **Breaking:** `flush()` sends only the changed rectangle, not whole rows,
  and may call `send_pixels` several times for one window. A
  `ControllerInterface` must send RAMWR only for the first pixels after a
  command, and continue from there in later calls.
- `Rgb565` fills write two pixels per store.
- **Breaking:** `build()` returns `InvalidConfiguration` when the color type does not match
  the `ColorMode`, or a framebuffer is smaller than the display. `Gray8`
  matches no mode, as the controller has no one-byte pixel format.

### Fixed

- `fill_solid` past the left or top edge no longer panics (buffered modes) or
  sends a bogus window (unbuffered).
- Double-buffered `fill_contiguous` from a negative position no longer panics.
- `Framebuffer::heap` no longer passes the buffer through the stack, which
  overflowed it in debug builds.
- `mark_dirty` ignores rows past the display, which made `flush` panic.
- `full_flush`, `flush_front` and the double-buffered `flush` send one frame
  of a framebuffer larger than the display, not all of it.

## [0.1.1] - 2026-03-30

### Added

- `embedded-graphics` cargo feature (on by default) gating all
  `embedded-graphics-core` dependencies, `DrawTarget` implementations,
  buffering modes (`Buffered`, `DoubleBuffered`, `Unbuffered`), and the
  `St77916Color` trait.
- `DriverResult<T, IFACE, RST>` type alias for cleaner function signatures.
- Tests for double-buffered mode, sleep, display on/off, MADCTL, and
  brightness.

### Changed

- `embedded-graphics-core` is now an optional dependency.
- Color trait, buffer types, builder transitions, and `DrawTarget` impls moved
  from `lib.rs` into a dedicated `embedded_graphics` module with a single
  feature gate.

## [0.1.0] - 2026-03-23

### Added

- Initial release.
- Core driver: `ControllerInterface`, `ResetInterface` traits, builder pattern,
  `set_window`, `send_pixels`, sleep, MADCTL, brightness.
- Full ST77916 command set from the datasheet (V1.0, Sitronix, 2022/08).
- Three buffering modes: unbuffered, single-buffered with dirty band tracking,
  double-buffered.
- `DrawTarget` implementations for all buffered modes.
- `St77916Color` trait with optimized impls for Rgb565, Rgb888, Gray8.
- `Framebuffer` type supporting static and heap allocation.
- Comprehensive test suite.
