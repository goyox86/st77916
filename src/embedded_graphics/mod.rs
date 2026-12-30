//! `embedded-graphics` integration for the ST77916 driver.
//!
//! This module provides [`DrawTarget`] implementations and buffering modes
//! for use with the `embedded-graphics` ecosystem.  It is compiled only when
//! the `embedded-graphics` cargo feature is enabled (on by default).

mod buffering;
mod draw_target;
mod readback;

pub use buffering::{Buffered, DoubleBuffered, Framebuffer, Unbuffered, framebuffer_size};

use core::marker::PhantomData;

use embedded_graphics_core::pixelcolor::raw::{RawData, RawU16};
use embedded_graphics_core::pixelcolor::{Gray8, GrayColor, Rgb565, Rgb888, RgbColor};
use embedded_graphics_core::prelude::PixelColor;
use embedded_hal::delay::DelayNs;

use crate::{
    ColorMode, ControllerInterface, DisplaySize, DriverError, DriverResult, ResetInterface,
    St77916, St77916Builder,
};

// ---------------------------------------------------------------------------
// Color encoding trait
// ---------------------------------------------------------------------------

/// Pixel color encoding for the ST77916 framebuffer.
///
/// Implementors define how a color is serialized into the framebuffer's byte
/// layout: `Rgb565` big-endian, `Rgb888` as red, green and blue bytes, `Gray8` as
/// one byte. The controller has no format for `Gray8`, so `build()` rejects it.
///
/// The trait provides default `fill_row` and `fill_buf` methods that fill
/// memory by repeating `encode()`. Color types can override these for faster
/// fills — for example, [`Rgb565`] stores two pixels per 32-bit word.
pub trait St77916Color: PixelColor + Copy {
    /// Bytes each pixel takes in the framebuffer.
    const BYTES_PER_PIXEL: usize;

    /// Encode a single pixel into `out[..BYTES_PER_PIXEL]` in big-endian order.
    fn encode(self, out: &mut [u8]);

    /// Decode a single pixel from `bytes[..BYTES_PER_PIXEL]` — the inverse of
    /// [`encode`](Self::encode). Used by framebuffer read-back.
    fn decode(bytes: &[u8]) -> Self;

    /// Fill a row slice with a single repeated color.
    fn fill_row(color: Self, row: &mut [u8]) {
        let bpp = Self::BYTES_PER_PIXEL;
        let mut tmp = [0u8; 4];
        color.encode(&mut tmp[..bpp]);
        for chunk in row.chunks_exact_mut(bpp) {
            chunk.copy_from_slice(&tmp[..bpp]);
        }
    }

    /// Fill an entire buffer with a single color.
    fn fill_buf(color: Self, buf: &mut [u8]) {
        Self::fill_row(color, buf);
    }
}

impl St77916Color for Rgb565 {
    const BYTES_PER_PIXEL: usize = 2;

    #[inline]
    fn encode(self, out: &mut [u8]) {
        let raw = RawU16::from(self).into_inner();
        out[0] = (raw >> 8) as u8;
        out[1] = raw as u8;
    }

    #[inline]
    fn decode(bytes: &[u8]) -> Self {
        Rgb565::from(RawU16::new(((bytes[0] as u16) << 8) | bytes[1] as u16))
    }

    /// Stores two pixels per aligned 32-bit word rather than a byte at a
    /// time; a colour of two equal bytes is a byte fill.
    fn fill_row(color: Self, row: &mut [u8]) {
        let mut px = [0u8; 2];
        color.encode(&mut px);
        // Whole pixels only, as the per-pixel fill writes.
        let len = row.len() & !1;
        let row = &mut row[..len];
        if px[0] == px[1] {
            row.fill(px[0]);
            return;
        }
        // SAFETY: any four bytes are a valid `u32`.
        let (head, words, tail) = unsafe { row.align_to_mut::<u32>() };
        // Byte `i` of the row is `px[i % 2]`.
        for (i, b) in head.iter_mut().enumerate() {
            *b = px[i & 1];
        }
        let (a, b) = (px[head.len() & 1], px[(head.len() + 1) & 1]);
        words.fill(u32::from_ne_bytes([a, b, a, b]));
        // Words are an even number of bytes, so the tail starts like them.
        for (i, t) in tail.iter_mut().enumerate() {
            *t = if i & 1 == 0 { a } else { b };
        }
    }
}

impl St77916Color for Rgb888 {
    const BYTES_PER_PIXEL: usize = 3;

    #[inline]
    fn encode(self, out: &mut [u8]) {
        out[0] = self.r();
        out[1] = self.g();
        out[2] = self.b();
    }

    #[inline]
    fn decode(bytes: &[u8]) -> Self {
        Rgb888::new(bytes[0], bytes[1], bytes[2])
    }

    fn fill_buf(color: Self, buf: &mut [u8]) {
        let r = color.r();
        let g = color.g();
        let b = color.b();
        if r == g && r == b {
            buf.fill(r);
        } else {
            for chunk in buf.as_chunks_mut::<3>().0 {
                chunk[0] = r;
                chunk[1] = g;
                chunk[2] = b;
            }
        }
    }
}

impl St77916Color for Gray8 {
    const BYTES_PER_PIXEL: usize = 1;

    #[inline]
    fn encode(self, out: &mut [u8]) {
        out[0] = self.luma();
    }

    #[inline]
    fn decode(bytes: &[u8]) -> Self {
        Gray8::new(bytes[0])
    }

    fn fill_buf(color: Self, buf: &mut [u8]) {
        buf.fill(color.luma());
    }
}

// ---------------------------------------------------------------------------
// Builder transition methods
// ---------------------------------------------------------------------------

impl<IFACE, RST> St77916Builder<IFACE, RST, ()>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Opt into an internal framebuffer with `DrawTarget` support.
    ///
    /// ```ignore
    /// .buffered::<Rgb565>(Framebuffer::heap::<FB_SIZE>())
    /// ```
    pub fn buffered<COLOR: St77916Color>(
        self,
        framebuffer: Framebuffer,
    ) -> St77916Builder<IFACE, RST, Buffered<COLOR>> {
        St77916Builder {
            interface: self.interface,
            reset: self.reset,
            config: self.config,
            init_commands: self.init_commands,
            buffer: Buffered {
                data: framebuffer,
                dirty: buffering::DirtyRect::clean(),
                _color: PhantomData,
            },
        }
    }

    /// Opt into double-buffered rendering with `DrawTarget` support.
    ///
    /// ```ignore
    /// .double_buffered::<Rgb565>(fb1, fb2)
    /// ```
    pub fn double_buffered<COLOR: St77916Color>(
        self,
        fb1: Framebuffer,
        fb2: Framebuffer,
    ) -> St77916Builder<IFACE, RST, DoubleBuffered<COLOR>> {
        St77916Builder {
            interface: self.interface,
            reset: self.reset,
            config: self.config,
            init_commands: self.init_commands,
            buffer: DoubleBuffered {
                bufs: [fb1, fb2],
                back_idx: 0,
                _color: PhantomData,
            },
        }
    }

    /// Opt into `DrawTarget` support without a framebuffer.
    ///
    /// ```ignore
    /// .unbuffered::<Rgb565>()
    /// ```
    pub fn unbuffered<COLOR: St77916Color>(self) -> St77916Builder<IFACE, RST, Unbuffered<COLOR>> {
        St77916Builder {
            interface: self.interface,
            reset: self.reset,
            config: self.config,
            init_commands: self.init_commands,
            buffer: Unbuffered {
                _color: PhantomData,
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Build impls for buffered variants
// ---------------------------------------------------------------------------

/// Checks that `COLOR` is stored in the size the controller is told to
/// expect, and that each framebuffer holds a whole frame of it.
fn check_config<COLOR: St77916Color>(
    size: DisplaySize,
    color: &ColorMode,
    framebuffers: &[Framebuffer],
) -> Result<(), &'static str> {
    if COLOR::BYTES_PER_PIXEL != color.bytes_per_pixel() {
        return Err("Color type does not match the color mode");
    }
    let frame = size.width as usize * size.height as usize * COLOR::BYTES_PER_PIXEL;
    if framebuffers.iter().any(|fb| fb.len() < frame) {
        return Err("Framebuffer smaller than the display");
    }
    Ok(())
}

impl<IFACE, RST, COLOR: St77916Color> St77916Builder<IFACE, RST, Unbuffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Build the driver.
    ///
    /// Fails with [`DriverError::InvalidConfiguration`], before touching the
    /// panel, if the size of `COLOR` does not match `color`.
    pub fn build<DELAY>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<St77916<IFACE, RST, Unbuffered<COLOR>>, IFACE, RST>
    where
        DELAY: DelayNs,
    {
        check_config::<COLOR>(self.config, &color, &[])
            .map_err(DriverError::InvalidConfiguration)?;
        crate::build_driver(
            self.interface,
            self.reset,
            self.config,
            self.init_commands,
            self.buffer,
            delay,
            color,
        )
    }
}

impl<IFACE, RST, COLOR: St77916Color> St77916Builder<IFACE, RST, Buffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Build the driver.
    ///
    /// Fails with [`DriverError::InvalidConfiguration`], before touching the
    /// panel, if the size of `COLOR` does not match `color` or the
    /// framebuffer is smaller than the display.
    pub fn build<DELAY>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<St77916<IFACE, RST, Buffered<COLOR>>, IFACE, RST>
    where
        DELAY: DelayNs,
    {
        check_config::<COLOR>(
            self.config,
            &color,
            core::slice::from_ref(&self.buffer.data),
        )
        .map_err(DriverError::InvalidConfiguration)?;
        crate::build_driver(
            self.interface,
            self.reset,
            self.config,
            self.init_commands,
            self.buffer,
            delay,
            color,
        )
    }
}

impl<IFACE, RST, COLOR: St77916Color> St77916Builder<IFACE, RST, DoubleBuffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Build the driver.
    ///
    /// Fails with [`DriverError::InvalidConfiguration`], before touching the
    /// panel, if the size of `COLOR` does not match `color` or a
    /// framebuffer is smaller than the display.
    pub fn build<DELAY>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<St77916<IFACE, RST, DoubleBuffered<COLOR>>, IFACE, RST>
    where
        DELAY: DelayNs,
    {
        check_config::<COLOR>(self.config, &color, &self.buffer.bufs)
            .map_err(DriverError::InvalidConfiguration)?;
        crate::build_driver(
            self.interface,
            self.reset,
            self.config,
            self.init_commands,
            self.buffer,
            delay,
            color,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The per-pixel fill `Rgb565::fill_row` replaces.
    fn fill_per_pixel(color: Rgb565, row: &mut [u8]) {
        let mut px = [0u8; 2];
        color.encode(&mut px);
        for chunk in row.as_chunks_mut::<2>().0 {
            *chunk = px;
        }
    }

    #[test]
    fn rgb565_fill_row_writes_what_the_per_pixel_fill_writes() {
        // Red, teal, and 0x2121, whose two bytes match.
        let colors = [
            Rgb565::new(31, 0, 0),
            Rgb565::new(0, 63, 31),
            Rgb565::new(4, 9, 1),
            Rgb565::BLACK,
        ];
        for color in colors {
            // Every start mod 4 and every length, odd ones included.
            for start in 0..8 {
                for len in 0..=24 {
                    let mut want = [0xA5u8; 40];
                    let mut got = want;
                    fill_per_pixel(color, &mut want[start..start + len]);
                    Rgb565::fill_row(color, &mut got[start..start + len]);
                    assert_eq!(got, want, "{color:?} from byte {start}, {len} bytes");
                }
            }
        }
    }
}
