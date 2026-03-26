# st77916

A `no_std` Rust driver for the **Sitronix ST77916** TFT-LCD display controller
(360×390, 262K color) with `embedded-graphics` support.

The ST77916 is found in round and square LCD modules driven over QSPI, SPI, or
parallel interfaces. It is used in boards such as the
**Waveshare ESP32-S3 Knob Touch LCD 1.8"** (360×360, QSPI).

## Acknowledgements

This crate is heavily inspired by
[theembeddedrustacean/sh8601-rs](https://github.com/theembeddedrustacean/sh8601-rs).
The trait-based architecture (`ControllerInterface`, `ResetInterface`), builder
pattern, framebuffer design, and `embedded-graphics` integration all follow the
patterns established in that crate. Many thanks to the author for the excellent
reference implementation.

## Features

- Generic over communication interface — implement `ControllerInterface` for
  QSPI, SPI, parallel, or any other bus.
- Generic over reset pin — GPIO, I2C expander, or any other mechanism via
  `ResetInterface`.
- Full ST77916 command set from the datasheet (V1.0, Sitronix, 2022/08):
  - **Command Table 1** — standard MIPI DCS commands (SLPOUT, DISPON, CASET,
    RASET, RAMWR, MADCTL, COLMOD, etc.)
  - **Command Table 2** — manufacturer command set (VRHPS, VRHNS, VCOMS, gamma
    curves, frame rate control, power control, resolution set, GIP timing,
    etc.)
  - **Page select** registers (CSC1–CSC4: 0xF0–0xF3) for accessing MCS pages.
  - **QSPI opcodes** (0x02 single-line write, 0x32 quad-output write, etc.)
- Builder pattern with `with_init_commands()` for vendor-specific panel init
  sequences.
- Static or heap-allocated framebuffer.
- `embedded-graphics` `DrawTarget` implementation with optimized `fill_solid`,
  `fill_contiguous`, and `clear`.
- RGB565, RGB888, and Gray8 color formats.

## Usage

```rust
use st77916::{St77916Driver, DisplaySize, ColorMode, framebuffer_size};

const SIZE: DisplaySize = DisplaySize::new(360, 360);
const FB: usize = framebuffer_size(SIZE, ColorMode::Rgb565);

// With custom panel init (typical for real hardware):
let driver = St77916Driver::builder(qspi_interface, gpio_reset, SIZE)
    .with_init_commands(&PANEL_INIT_SEQUENCE)
    .build_heap::<_, FB>(ColorMode::Rgb565, &mut delay)
    .expect("display init failed");

// Or with the minimal default init:
let driver = St77916Driver::new_heap::<_, FB>(
    qspi_interface, gpio_reset, ColorMode::Rgb565, SIZE, delay,
).expect("display init failed");
```

Draw with `embedded-graphics` and flush:

```rust
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle};
use embedded_graphics::pixelcolor::Rgb565;

Circle::new(Point::new(100, 100), 50)
    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
    .draw(&mut driver)?;

driver.flush().expect("flush failed");
```

## QSPI Protocol

The ST77916 QSPI interface (datasheet Section 8.8.5) uses:

| Opcode | Mode | Description |
|--------|------|-------------|
| `0x02` | PP   | Single-line cmd + addr + data (register writes) |
| `0x32` | PP4O | Single-line cmd + addr, quad-line data (pixel writes) |
| `0x0B` | FAST READ | Single-line read with dummy byte |

Address format: `[0x00, command_byte, 0x00]` (24-bit).

This is the same framing used by the SH8601 and other similar controllers,
so a QSPI implementation written for one will work with the other.

## Datasheet

The ST77916 datasheet (V1.0, 264 pages) is hosted by Espressif:

https://dl.espressif.com/AE/esp-iot-solution/ST77916_SPEC_V1.0.pdf

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  http://www.apache.org/licenses/LICENSE-2.0)
- MIT License ([LICENSE-MIT](LICENSE-MIT) or
  http://opensource.org/licenses/MIT)

at your option.
