//! Framebuffer management, dirty-rectangle tracking, and buffer marker types.

extern crate alloc;

use alloc::boxed::Box;
use core::marker::PhantomData;

use super::St77916Color;
use crate::{ControllerInterface, DriverError, DriverResult, ResetInterface, St77916};

// ---------------------------------------------------------------------------
// Framebuffer
// ---------------------------------------------------------------------------

/// Holds either a static or heap-allocated framebuffer.
pub enum Framebuffer {
    /// Borrowed for the rest of the program, such as from a `static`.
    Static(&'static mut [u8]),
    /// Allocated; see [`heap`](Self::heap).
    Heap(Box<[u8]>),
}

impl Framebuffer {
    /// Allocate a zeroed heap framebuffer of `N` bytes.
    pub fn heap<const N: usize>() -> Self {
        // Not `Box::new([0; N])`, which may build the array on the stack.
        Framebuffer::Heap(alloc::vec![0u8; N].into_boxed_slice())
    }

    /// The bytes, to write to.
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        match self {
            Framebuffer::Static(arr) => arr,
            Framebuffer::Heap(boxed) => boxed,
        }
    }

    /// The bytes.
    pub fn as_slice(&self) -> &[u8] {
        match self {
            Framebuffer::Static(arr) => arr,
            Framebuffer::Heap(boxed) => boxed,
        }
    }

    /// Size in bytes.
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    /// Whether it has no bytes at all.
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }
}

impl core::ops::Deref for Framebuffer {
    type Target = [u8];
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl core::ops::DerefMut for Framebuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.as_mut_slice()
    }
}

/// The whole frame at the start of a framebuffer, which may be larger.
fn frame<COLOR: St77916Color>(framebuffer: &[u8], display: crate::DisplaySize) -> &[u8] {
    &framebuffer[..display.width as usize * display.height as usize * COLOR::BYTES_PER_PIXEL]
}

/// Compute framebuffer size in bytes for a given display and color mode.
pub const fn framebuffer_size(display: crate::DisplaySize, color: crate::ColorMode) -> usize {
    (display.width as usize) * (display.height as usize) * color.bytes_per_pixel()
}

// ---------------------------------------------------------------------------
// Dirty rectangle tracker
// ---------------------------------------------------------------------------

/// Bytes of the stack buffer [`flush`](St77916::flush) gathers a partial
/// rectangle's rows in.
const FLUSH_STAGE: usize = 2048;

#[repr(align(4))]
struct Stage([u8; FLUSH_STAGE]);

/// Tracks the dirty rectangle of the framebuffer, inclusive.
///
/// When `y_min > y_max` the region is clean (nothing to flush).
/// Draw operations expand it; [`flush`](St77916::flush) resets it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DirtyRect {
    pub(crate) x_min: u16,
    pub(crate) x_max: u16,
    pub(crate) y_min: u16,
    pub(crate) y_max: u16,
}

impl DirtyRect {
    pub fn clean() -> Self {
        Self {
            x_min: u16::MAX,
            x_max: 0,
            y_min: u16::MAX,
            y_max: 0,
        }
    }

    #[inline]
    pub fn is_clean(&self) -> bool {
        self.y_min > self.y_max
    }

    #[inline]
    pub fn mark(&mut self, x_start: u16, x_end: u16, y_start: u16, y_end: u16) {
        self.x_min = self.x_min.min(x_start);
        self.x_max = self.x_max.max(x_end);
        self.y_min = self.y_min.min(y_start);
        self.y_max = self.y_max.max(y_end);
    }

    #[inline]
    pub fn mark_all(&mut self, width: u16, height: u16) {
        *self = Self {
            x_min: 0,
            x_max: width - 1,
            y_min: 0,
            y_max: height - 1,
        };
    }

    #[inline]
    pub fn reset(&mut self) {
        *self = Self::clean();
    }
}

// ---------------------------------------------------------------------------
// Buffer marker types
// ---------------------------------------------------------------------------

/// Single-buffered mode with dirty-rectangle tracking.
///
/// All `DrawTarget` operations write to the internal framebuffer and
/// automatically track the rectangle they modified.
/// [`flush()`](St77916::flush) sends only that rectangle.
pub struct Buffered<COLOR: St77916Color = embedded_graphics_core::pixelcolor::Rgb565> {
    pub(crate) data: Framebuffer,
    pub(crate) dirty: DirtyRect,
    pub(crate) _color: PhantomData<COLOR>,
}

/// Double-buffered mode: one frame can be sent while the next is drawn.
///
/// Drawing goes to the back buffer; [`swap_buffers()`](St77916::swap_buffers)
/// exchanges front and back, then [`flush_front()`](St77916::flush_front)
/// sends the completed frame.
pub struct DoubleBuffered<COLOR: St77916Color = embedded_graphics_core::pixelcolor::Rgb565> {
    pub(crate) bufs: [Framebuffer; 2],
    pub(crate) back_idx: usize,
    pub(crate) _color: PhantomData<COLOR>,
}

impl<COLOR: St77916Color> DoubleBuffered<COLOR> {
    pub(crate) fn back(&self) -> &Framebuffer {
        &self.bufs[self.back_idx]
    }

    pub(crate) fn back_mut(&mut self) -> &mut Framebuffer {
        &mut self.bufs[self.back_idx]
    }

    pub(crate) fn front(&self) -> &Framebuffer {
        &self.bufs[self.back_idx ^ 1]
    }
}

/// Unbuffered `DrawTarget` — each draw sends pixels directly to the display.
///
/// No framebuffer, but every draw call is a hardware transaction, and area
/// fills allocate one row of pixels.
pub struct Unbuffered<COLOR: St77916Color = embedded_graphics_core::pixelcolor::Rgb565> {
    pub(crate) _color: PhantomData<COLOR>,
}

// ---------------------------------------------------------------------------
// Buffered driver methods
// ---------------------------------------------------------------------------

impl<IFACE, RST, COLOR: St77916Color> St77916<IFACE, RST, Buffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Flush only the dirty region of the framebuffer to the display.
    ///
    /// If nothing has been drawn since the last flush, this is a no-op.
    pub fn flush(&mut self) -> DriverResult<(), IFACE, RST> {
        if self.buffer.dirty.is_clean() {
            return Ok(());
        }

        let DirtyRect {
            x_min,
            x_max,
            y_min,
            y_max,
        } = self.buffer.dirty;
        // Windows of whole pixel pairs, as the panel vendor's driver rounds
        // them, and rows that start and end on a word, as memcpy goes a byte
        // at a time otherwise on some targets.
        let unit = match COLOR::BYTES_PER_PIXEL % 4 {
            0 | 2 => 2,
            _ => 4,
        };
        let x_min = x_min & !(unit - 1);
        let x_max = (x_max | (unit - 1)).min(self.config.width - 1);
        let y_min = y_min & !1;
        let y_max = (y_max | 1).min(self.config.height - 1);
        let stride = self.config.width as usize * COLOR::BYTES_PER_PIXEL;
        self.set_window(x_min, y_min, x_max, y_max)?;
        if x_min > 0 || x_max < self.config.width - 1 {
            // Part of each row: the rows' slices, gathered into a few sends,
            // as each send has a cost of its own.
            let row = (x_max - x_min + 1) as usize * COLOR::BYTES_PER_PIXEL;
            let mut stage = Stage([0; FLUSH_STAGE]);
            let stage = &mut stage.0;
            let mut len = 0;
            for y in y_min..=y_max {
                let start = y as usize * stride + x_min as usize * COLOR::BYTES_PER_PIXEL;
                let slice = &self.buffer.data[start..start + row];
                if len + row > FLUSH_STAGE && len > 0 {
                    self.interface
                        .send_pixels(&stage[..len])
                        .map_err(DriverError::InterfaceError)?;
                    len = 0;
                }
                if row > FLUSH_STAGE {
                    self.interface
                        .send_pixels(slice)
                        .map_err(DriverError::InterfaceError)?;
                } else {
                    stage[len..len + row].copy_from_slice(slice);
                    len += row;
                }
            }
            if len > 0 {
                self.interface
                    .send_pixels(&stage[..len])
                    .map_err(DriverError::InterfaceError)?;
            }
        } else {
            // Whole rows are one contiguous slice.
            let start = y_min as usize * stride;
            let end = (y_max as usize + 1) * stride;
            self.interface
                .send_pixels(&self.buffer.data[start..end])
                .map_err(DriverError::InterfaceError)?;
        }

        self.buffer.dirty.reset();
        Ok(())
    }

    /// Flush the entire framebuffer, ignoring the dirty region.
    pub fn full_flush(&mut self) -> DriverResult<(), IFACE, RST> {
        self.set_window(0, 0, self.config.width - 1, self.config.height - 1)?;
        self.interface
            .send_pixels(frame::<COLOR>(&self.buffer.data, self.config))
            .map_err(DriverError::InterfaceError)?;
        self.buffer.dirty.reset();
        Ok(())
    }

    /// Get the framebuffer as a mutable byte slice.
    pub fn framebuffer_mut(&mut self) -> &mut [u8] {
        self.buffer.data.as_mut_slice()
    }

    /// Get the framebuffer as an immutable byte slice.
    pub fn framebuffer(&self) -> &[u8] {
        self.buffer.data.as_slice()
    }

    /// Mark a vertical band of whole rows as dirty, `y_end` included.
    ///
    /// Rows past the display are ignored, as is a band that ends before it
    /// starts.
    pub fn mark_dirty(&mut self, y_start: u16, y_end: u16) {
        let y_end = y_end.min(self.config.height - 1);
        if y_start > y_end {
            return;
        }
        self.buffer
            .dirty
            .mark(0, self.config.width - 1, y_start, y_end);
    }

    /// Mark the entire framebuffer as dirty.
    pub fn mark_all_dirty(&mut self) {
        self.buffer
            .dirty
            .mark_all(self.config.width, self.config.height);
    }

    /// Returns `true` if no draw operations have occurred since the last flush.
    pub fn is_clean(&self) -> bool {
        self.buffer.dirty.is_clean()
    }

    /// Flush a rectangular sub-region of the framebuffer, `x_end` and `y_end`
    /// included.
    ///
    /// The dirty region stays as it was, so the next [`flush`](Self::flush) may
    /// send these pixels again.
    pub fn partial_flush(
        &mut self,
        x_start: u16,
        x_end: u16,
        y_start: u16,
        y_end: u16,
    ) -> DriverResult<(), IFACE, RST> {
        self.set_window(x_start, y_start, x_end, y_end)?;
        let bpp = COLOR::BYTES_PER_PIXEL;
        let fb_stride = self.config.width as usize * bpp;
        let row_width = (x_end - x_start + 1) as usize * bpp;

        for y in y_start..=y_end {
            let offset = y as usize * fb_stride + x_start as usize * bpp;
            let row_end = offset + row_width;
            if row_end <= self.buffer.data.len() {
                self.interface
                    .send_pixels(&self.buffer.data[offset..row_end])
                    .map_err(DriverError::InterfaceError)?;
            } else {
                return Err(DriverError::InvalidConfiguration(
                    "Framebuffer slice out of bounds",
                ));
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Double-buffered driver methods
// ---------------------------------------------------------------------------

impl<IFACE, RST, COLOR: St77916Color> St77916<IFACE, RST, DoubleBuffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Swap front and back buffers.
    pub fn swap_buffers(&mut self) {
        self.buffer.back_idx ^= 1;
    }

    /// Flush the whole front buffer to the display.
    pub fn flush_front(&mut self) -> DriverResult<(), IFACE, RST> {
        self.set_window(0, 0, self.config.width - 1, self.config.height - 1)?;
        self.interface
            .send_pixels(frame::<COLOR>(self.buffer.front(), self.config))
            .map_err(DriverError::InterfaceError)
    }

    /// Flush the whole back buffer to the display, without swapping.
    pub fn flush(&mut self) -> DriverResult<(), IFACE, RST> {
        self.set_window(0, 0, self.config.width - 1, self.config.height - 1)?;
        self.interface
            .send_pixels(frame::<COLOR>(self.buffer.back(), self.config))
            .map_err(DriverError::InterfaceError)
    }

    /// Get the back buffer as a mutable byte slice.
    pub fn back_buffer_mut(&mut self) -> &mut [u8] {
        self.buffer.back_mut().as_mut_slice()
    }

    /// Get the front buffer as an immutable byte slice.
    pub fn front_buffer(&self) -> &[u8] {
        self.buffer.front().as_slice()
    }
}
