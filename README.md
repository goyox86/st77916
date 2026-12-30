# st77916

A `no_std` driver for the Sitronix ST77916 display controller (up to 360x390,
262K colors).

## Features

- Works over any bus, through `ControllerInterface`, and any reset line, through
  `ResetInterface`.
- `embedded-graphics` `DrawTarget`, with or without a framebuffer.
- Sends only the rectangle that changed.
- Framebuffer read-back through `ReadbackTarget`.
- `Rgb565` with `ColorMode::Rgb565`, `Rgb888` with `ColorMode::Rgb666`.
- Your panel's own init sequence, with `with_init_commands()`.
- Constants for the datasheet's commands, in `commands`.

It needs `alloc`.

## Usage

```toml
[dependencies]
st77916 = "0.2"
```

```rust,ignore
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle};
use st77916::{ColorMode, DisplaySize, Framebuffer, St77916, framebuffer_size};

const SIZE: DisplaySize = DisplaySize::new(360, 390);
const FB_SIZE: usize = framebuffer_size(SIZE, ColorMode::Rgb565);

let mut display = St77916::builder(interface, reset, SIZE)
    .with_init_commands(PANEL_INIT)
    .buffered::<Rgb565>(Framebuffer::heap::<FB_SIZE>())
    .build(ColorMode::Rgb565, &mut delay)?;

Circle::new(Point::new(100, 100), 50)
    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
    .draw(&mut display)
    .unwrap(); // cannot fail

display.flush()?;
```

`PANEL_INIT` is a list of `(command, parameters, delay_ms)`. It replaces the
default sequence, so it must also set COLMOD, leave sleep and turn the display on.

The default sequence turns color inversion on, as IPS panels usually need. If
yours does not, send `commands::INVOFF` after `build()`.

### Modes

| Builder call         | Framebuffers | To show a frame                        |
| -------------------- | ------------ | -------------------------------------- |
| `.buffered()`        | 1            | `flush()`, sends what changed          |
| `.double_buffered()` | 2            | `swap_buffers()`, then `flush_front()` |
| `.unbuffered()`      | none         | nothing, each draw goes to the panel   |
| none                 | none         | `set_window()`, then `send_pixels()`   |

The last one is not a `DrawTarget`, and the only one without the default
`embedded-graphics` feature.

In the buffered mode, call `mark_dirty()` after writing to `framebuffer_mut()`,
or `full_flush()` to send everything.

### Implementing `ControllerInterface` for QSPI

| Opcode | Use                     | Address           | Data    |
| ------ | ----------------------- | ----------------- | ------- |
| `0x02` | Commands and parameters | `00 <command> 00` | 1 line  |
| `0x32` | Pixels                  | `00 <command> 00` | 4 lines |

`send_pixels()` may be called several times per window. Send RAMWR (`0x2C`) only
for the first pixels after a command, and continue from there in later calls.
If each call is a transfer of its own, use RAMWRC (`0x3C`) for the later ones.

`ResetInterface::reset()` must hold the line low for at least 10 µs, then wait
120 ms.

## Datasheet

[ST77916 V1.0](https://dl.espressif.com/AE/esp-iot-solution/ST77916_SPEC_V1.0.pdf)

## Acknowledgements

Based on the design of
[sh8601-rs](https://github.com/theembeddedrustacean/sh8601-rs).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
