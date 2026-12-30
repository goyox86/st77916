//! `DrawTarget` implementations for all buffered modes.

extern crate alloc;

use super::St77916Color;
use super::buffering::{Buffered, DoubleBuffered, Unbuffered};
use crate::{ControllerInterface, DriverError, ResetInterface, St77916};
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::prelude::*;
use embedded_graphics_core::primitives::Rectangle;

// ===========================================================================
// Buffered DrawTarget — writes to framebuffer, flushed explicitly
// ===========================================================================

impl<IFACE, RST, COLOR> DrawTarget for St77916<IFACE, RST, Buffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St77916Color,
{
    type Color = COLOR;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let w = self.config.width as i32;
        let h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = self.config.width as usize * bpp;

        let (mut x_min, mut x_max) = (i32::MAX, 0);
        let (mut y_min, mut y_max) = (i32::MAX, 0);

        for Pixel(coord, color) in pixels.into_iter() {
            if coord.x >= 0 && coord.x < w && coord.y >= 0 && coord.y < h {
                let offset = coord.y as usize * stride + coord.x as usize * bpp;
                color.encode(&mut self.buffer.data[offset..offset + bpp]);
                x_min = x_min.min(coord.x);
                x_max = x_max.max(coord.x);
                y_min = y_min.min(coord.y);
                y_max = y_max.max(coord.y);
            }
        }

        if y_min <= y_max {
            self.buffer
                .dirty
                .mark(x_min as u16, x_max as u16, y_min as u16, y_max as u16);
        }
        Ok(())
    }

    #[inline]
    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let disp_w = self.config.width as i32;
        let disp_h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = self.config.width as usize * bpp;

        let x0 = area.top_left.x.max(0);
        let y0 = area.top_left.y.max(0);
        let x1 = (area.top_left.x + area.size.width as i32).min(disp_w);
        let y1 = (area.top_left.y + area.size.height as i32).min(disp_h);

        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }

        self.buffer
            .dirty
            .mark(x0 as u16, (x1 - 1) as u16, y0 as u16, (y1 - 1) as u16);

        let area_w = area.size.width as usize;
        let clipped_w = (x1 - x0) as usize;
        let skip_left = (x0 - area.top_left.x) as usize;
        let skip_right = (area_w as i32 - (x1 - area.top_left.x)) as usize;
        let skip_top = ((y0 - area.top_left.y) as usize) * area_w;

        let fb = self.buffer.data.as_mut_slice();
        let mut iter = colors.into_iter();

        for _ in 0..skip_top {
            iter.next();
        }

        for y in y0..y1 {
            let row_start = y as usize * stride + x0 as usize * bpp;

            for _ in 0..skip_left {
                iter.next();
            }

            let row = &mut fb[row_start..row_start + clipped_w * bpp];
            for (chunk, color) in row.chunks_exact_mut(bpp).zip(&mut iter) {
                color.encode(chunk);
            }

            for _ in 0..skip_right {
                iter.next();
            }
        }

        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let disp_w = self.config.width as i32;
        let disp_h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = self.config.width as usize * bpp;

        let x0 = area.top_left.x.max(0);
        let y0 = area.top_left.y.max(0);
        let x1 = (area.top_left.x + area.size.width as i32).min(disp_w);
        let y1 = (area.top_left.y + area.size.height as i32).min(disp_h);

        // Compared signed: past the left or top edge, x1 or y1 is negative.
        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }
        let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);

        self.buffer
            .dirty
            .mark(x0 as u16, (x1 - 1) as u16, y0 as u16, (y1 - 1) as u16);

        let row_bytes = (x1 - x0) * bpp;
        let fb = self.buffer.data.as_mut_slice();

        for y in y0..y1 {
            let start = y * stride + x0 * bpp;
            COLOR::fill_row(color, &mut fb[start..start + row_bytes]);
        }

        Ok(())
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        COLOR::fill_buf(color, &mut self.buffer.data);
        self.buffer
            .dirty
            .mark_all(self.config.width, self.config.height);
        Ok(())
    }
}

impl<IFACE, RST, COLOR> OriginDimensions for St77916<IFACE, RST, Buffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St77916Color,
{
    fn size(&self) -> Size {
        Size::new(self.config.width as u32, self.config.height as u32)
    }
}

// ===========================================================================
// Unbuffered DrawTarget — sends pixels directly to the display
// ===========================================================================

impl<IFACE, RST, COLOR> DrawTarget for St77916<IFACE, RST, Unbuffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St77916Color,
{
    type Color = COLOR;
    type Error = DriverError<IFACE::Error, RST::Error>;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let w = self.config.width as i32;
        let h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;

        for Pixel(coord, color) in pixels.into_iter() {
            if coord.x >= 0 && coord.x < w && coord.y >= 0 && coord.y < h {
                let x = coord.x as u16;
                let y = coord.y as u16;
                self.set_window(x, y, x, y)?;
                let mut buf = [0u8; 4];
                color.encode(&mut buf[..bpp]);
                self.send_pixels(&buf[..bpp])?;
            }
        }
        Ok(())
    }

    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let disp_w = self.config.width as i32;
        let disp_h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;

        let x0 = area.top_left.x.max(0);
        let y0 = area.top_left.y.max(0);
        let x1 = (area.top_left.x + area.size.width as i32).min(disp_w);
        let y1 = (area.top_left.y + area.size.height as i32).min(disp_h);

        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }

        let area_w = area.size.width as usize;
        let clipped_w = (x1 - x0) as usize;
        let skip_left = (x0 - area.top_left.x) as usize;
        let skip_right = (area_w as i32 - (x1 - area.top_left.x)) as usize;
        let skip_top = ((y0 - area.top_left.y) as usize) * area_w;

        self.set_window(x0 as u16, y0 as u16, (x1 - 1) as u16, (y1 - 1) as u16)?;

        let mut iter = colors.into_iter();
        let row_bytes = clipped_w * bpp;
        let mut row_buf = alloc::vec![0u8; row_bytes];

        for _ in 0..skip_top {
            iter.next();
        }

        for _y in y0..y1 {
            for _ in 0..skip_left {
                iter.next();
            }

            for chunk in row_buf.chunks_exact_mut(bpp) {
                if let Some(color) = iter.next() {
                    color.encode(chunk);
                } else {
                    return Ok(());
                }
            }

            self.send_pixels(&row_buf)?;

            for _ in 0..skip_right {
                iter.next();
            }
        }

        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let disp_w = self.config.width as i32;
        let disp_h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;

        let x0 = area.top_left.x.max(0);
        let y0 = area.top_left.y.max(0);
        let x1 = (area.top_left.x + area.size.width as i32).min(disp_w);
        let y1 = (area.top_left.y + area.size.height as i32).min(disp_h);

        // Compared signed: past the left or top edge, x1 or y1 is negative.
        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }

        self.set_window(x0 as u16, y0 as u16, (x1 - 1) as u16, (y1 - 1) as u16)?;

        let width = (x1 - x0) as usize;
        let height = (y1 - y0) as usize;
        let row_bytes = width * bpp;
        let mut row_buf = alloc::vec![0u8; row_bytes];
        COLOR::fill_row(color, &mut row_buf);

        for _ in 0..height {
            self.send_pixels(&row_buf)?;
        }

        Ok(())
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        let w = self.config.width;
        let h = self.config.height;
        let bpp = COLOR::BYTES_PER_PIXEL;

        self.set_window(0, 0, w - 1, h - 1)?;

        let row_bytes = w as usize * bpp;
        let mut row_buf = alloc::vec![0u8; row_bytes];
        COLOR::fill_row(color, &mut row_buf);

        for _ in 0..h {
            self.send_pixels(&row_buf)?;
        }

        Ok(())
    }
}

impl<IFACE, RST, COLOR> OriginDimensions for St77916<IFACE, RST, Unbuffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St77916Color,
{
    fn size(&self) -> Size {
        Size::new(self.config.width as u32, self.config.height as u32)
    }
}

// ===========================================================================
// DoubleBuffered DrawTarget — writes to back buffer, flushed explicitly
// ===========================================================================

impl<IFACE, RST, COLOR> DrawTarget for St77916<IFACE, RST, DoubleBuffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St77916Color,
{
    type Color = COLOR;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let w = self.config.width as i32;
        let h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = self.config.width as usize * bpp;
        let fb = self.buffer.back_mut().as_mut_slice();

        for Pixel(coord, color) in pixels.into_iter() {
            if coord.x >= 0 && coord.x < w && coord.y >= 0 && coord.y < h {
                let offset = coord.y as usize * stride + coord.x as usize * bpp;
                color.encode(&mut fb[offset..offset + bpp]);
            }
        }
        Ok(())
    }

    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let disp_w = self.config.width as i32;
        let disp_h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = self.config.width as usize * bpp;

        let x0 = area.top_left.x.max(0);
        let y0 = area.top_left.y.max(0);
        let x1 = (area.top_left.x + area.size.width as i32).min(disp_w);
        let y1 = (area.top_left.y + area.size.height as i32).min(disp_h);

        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }

        let area_w = area.size.width as usize;
        let clipped_w = (x1 - x0) as usize;
        let skip_left = (x0 - area.top_left.x) as usize;
        let skip_right = (area_w as i32 - (x1 - area.top_left.x)) as usize;
        let skip_top = ((y0 - area.top_left.y) as usize) * area_w;

        let fb = self.buffer.back_mut().as_mut_slice();
        let mut iter = colors.into_iter();

        for _ in 0..skip_top {
            iter.next();
        }

        for y in y0..y1 {
            let row_start = y as usize * stride + x0 as usize * bpp;

            for _ in 0..skip_left {
                iter.next();
            }

            let row = &mut fb[row_start..row_start + clipped_w * bpp];
            for (chunk, color) in row.chunks_exact_mut(bpp).zip(&mut iter) {
                color.encode(chunk);
            }

            for _ in 0..skip_right {
                iter.next();
            }
        }

        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let disp_w = self.config.width as i32;
        let disp_h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = self.config.width as usize * bpp;

        let x0 = area.top_left.x.max(0);
        let y0 = area.top_left.y.max(0);
        let x1 = (area.top_left.x + area.size.width as i32).min(disp_w);
        let y1 = (area.top_left.y + area.size.height as i32).min(disp_h);

        // Compared signed: past the left or top edge, x1 or y1 is negative.
        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }
        let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);

        let row_bytes = (x1 - x0) * bpp;
        let fb = self.buffer.back_mut().as_mut_slice();

        for y in y0..y1 {
            let start = y * stride + x0 * bpp;
            COLOR::fill_row(color, &mut fb[start..start + row_bytes]);
        }
        Ok(())
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        COLOR::fill_buf(color, self.buffer.back_mut().as_mut_slice());
        Ok(())
    }
}

impl<IFACE, RST, COLOR> OriginDimensions for St77916<IFACE, RST, DoubleBuffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St77916Color,
{
    fn size(&self) -> Size {
        Size::new(self.config.width as u32, self.config.height as u32)
    }
}
