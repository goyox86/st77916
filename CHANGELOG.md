# Changelog

All notable changes to the `st77916` crate are documented here. The
format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

While the crate is pre-`1.0`, breaking changes bump the **minor**
version (`0.y`), per SemVer's `0.x` rule.

## [Unreleased]

Fixes off-screen drawing and flushes only what changed. The next release
is a **minor** (breaking) bump: `build()` rejects configurations it used
to accept, `St77916Color` gains a required method, and
`ControllerInterface::send_pixels` may now be called several times per
window. The last does not show up as a compile error, so check your
interface before upgrading.

### Added

- **`ReadbackTarget`** for `Buffered` and `DoubleBuffered` — reads pixels
  back from the framebuffer, through `embedded-graphics-readback`.
  `DoubleBuffered` reads the back buffer.
- **`St77916Color::decode`** — the inverse of `encode`, used by read-back.
  It is a required method, so your own implementations of the trait need
  to add it.

### Changed

- **`flush()` sends only the changed rectangle**, not whole rows, in the
  single-buffered mode. A rectangle narrower than the display can go out in
  several `send_pixels` calls. A `ControllerInterface` must send RAMWR
  only for the first pixels after a command and continue from there in
  later calls. One that starts every call with RAMWR garbles the panel.
- **`build()` returns `InvalidConfiguration`** when the color type does
  not match the `ColorMode`, or a framebuffer is smaller than the display.
  `Gray8` matches no mode, as the controller has no one-byte pixel format,
  so it is always rejected.
- **`Rgb565` fills** write two pixels per store.

### Fixed

- **Panic when filling an area wholly past the left or top edge.** The
  clipped edges were cast to unsigned before the check for an empty area.
  The unbuffered mode sent a bogus window and its pixels instead.
- **Panic in the double-buffered `fill_contiguous`** from a negative
  position, in debug builds, and in release when the area was wholly
  off-screen.
- **Stack overflow in `Framebuffer::heap`** in debug builds, which made
  the buffer on the stack before moving it to the heap.
- **Panic in `flush()` after `mark_dirty`** with rows past the display.
  They are now ignored, as is a band that ends before it starts.
- **`full_flush`, `flush_front` and the double-buffered `flush`** send one
  frame of a framebuffer larger than the display, not all of it.

### Packaging

- The MIT and Apache-2.0 license texts now ship with the crate.

## [0.1.1] - 2026-03-30

Makes `embedded-graphics` optional. A **patch** bump: the feature is on by
default.

### Added

- **`embedded-graphics` feature** (on by default) — gates all
  `embedded-graphics-core` dependencies, `DrawTarget` implementations,
  buffering modes (`Buffered`, `DoubleBuffered`, `Unbuffered`), and the
  `St77916Color` trait.
- **`DriverResult<T, IFACE, RST>`** — type alias for cleaner function
  signatures.
- Tests for double-buffered mode, sleep, display on/off, MADCTL, and
  brightness.

### Changed

- **`embedded-graphics-core`** is now an optional dependency.
- Color trait, buffer types, builder transitions, and `DrawTarget` impls
  moved from `lib.rs` into a dedicated `embedded_graphics` module with a
  single feature gate.

## [0.1.0] - 2026-03-23

Initial release.

### Added

- **Core driver** — `ControllerInterface` and `ResetInterface` traits,
  builder pattern, `set_window`, `send_pixels`, sleep, MADCTL, brightness.
- **Full ST77916 command set** from the datasheet (V1.0, Sitronix,
  2022/08).
- **Three buffering modes** — unbuffered, single-buffered with dirty band
  tracking, and double-buffered, with `DrawTarget` implementations for all
  buffered modes.
- **`St77916Color`** — color trait with optimized impls for `Rgb565`,
  `Rgb888` and `Gray8`.
- **`Framebuffer`** — static or heap allocated.
- Comprehensive test suite.
