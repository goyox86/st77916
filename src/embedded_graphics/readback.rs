//! `ReadbackTarget` implementations for the framebuffer-backed modes.
//!
//! Only the buffered modes keep pixels in RAM, so only they can read back —
//! [`Buffered`] from its single framebuffer, [`DoubleBuffered`] from the back
//! buffer (the frame currently being drawn). The unbuffered mode streams
//! straight to the panel and deliberately does not implement the trait.
//!
//! Reads are the inverse of the [`DrawTarget`](embedded_graphics_core::draw_target::DrawTarget)
//! write path: same `y * stride + x * bpp` addressing, [`St77916Color::decode`]
//! instead of `encode`. [`read_area`](ReadbackTarget::read_area) is overridden
//! to walk the framebuffer row-major rather than recompute the offset per pixel.

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::primitives::Rectangle;
use embedded_graphics_readback::ReadbackTarget;

use super::St77916Color;
use super::buffering::{Buffered, DoubleBuffered};
use crate::{ControllerInterface, ResetInterface, St77916};

/// Decode one bounds-checked framebuffer pixel.
#[inline]
fn read_pixel_from<COLOR: St77916Color>(
    fb: &[u8],
    width: u16,
    height: u16,
    p: Point,
) -> Option<COLOR> {
    if p.x < 0 || p.y < 0 || p.x >= width as i32 || p.y >= height as i32 {
        return None;
    }
    let bpp = COLOR::BYTES_PER_PIXEL;
    let offset = (p.y as usize * width as usize + p.x as usize) * bpp;
    Some(COLOR::decode(&fb[offset..offset + bpp]))
}

/// Decode `area` row-major into `out`, one slot per point (in-bounds or not),
/// returning how many in-bounds pixels were written. Matches the default
/// [`ReadbackTarget::read_area`] semantics but addresses the framebuffer
/// directly.
#[inline]
fn read_area_from<COLOR: St77916Color>(
    fb: &[u8],
    width: u16,
    height: u16,
    area: &Rectangle,
    out: &mut [COLOR],
) -> usize {
    let bpp = COLOR::BYTES_PER_PIXEL;
    let stride = width as usize * bpp;
    let mut written = 0;
    let mut slot = 0usize;
    for row in 0..area.size.height as i32 {
        let y = area.top_left.y + row;
        for col in 0..area.size.width as i32 {
            if slot >= out.len() {
                return written;
            }
            let x = area.top_left.x + col;
            if x >= 0 && y >= 0 && x < width as i32 && y < height as i32 {
                let offset = y as usize * stride + x as usize * bpp;
                out[slot] = COLOR::decode(&fb[offset..offset + bpp]);
                written += 1;
            }
            slot += 1;
        }
    }
    written
}

impl<IFACE, RST, COLOR> ReadbackTarget for St77916<IFACE, RST, Buffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St77916Color,
{
    fn read_pixel(&self, point: Point) -> Option<COLOR> {
        read_pixel_from::<COLOR>(
            self.buffer.data.as_slice(),
            self.config.width,
            self.config.height,
            point,
        )
    }

    fn read_area(&self, area: &Rectangle, out: &mut [COLOR]) -> usize {
        read_area_from::<COLOR>(
            self.buffer.data.as_slice(),
            self.config.width,
            self.config.height,
            area,
            out,
        )
    }
}

impl<IFACE, RST, COLOR> ReadbackTarget for St77916<IFACE, RST, DoubleBuffered<COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St77916Color,
{
    fn read_pixel(&self, point: Point) -> Option<COLOR> {
        read_pixel_from::<COLOR>(
            self.buffer.back().as_slice(),
            self.config.width,
            self.config.height,
            point,
        )
    }

    fn read_area(&self, area: &Rectangle, out: &mut [COLOR]) -> usize {
        read_area_from::<COLOR>(
            self.buffer.back().as_slice(),
            self.config.width,
            self.config.height,
            area,
            out,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_graphics_core::geometry::Size;
    use embedded_graphics_core::pixelcolor::{Rgb565, RgbColor};

    // A 4×4 RGB565 framebuffer, encoded the way the DrawTarget write path does.
    fn fb_4x4() -> [u8; 32] {
        let mut fb = [0u8; 32];
        // (1,2) = RED, (3,0) = GREEN — the rest black.
        Rgb565::RED.encode(&mut fb[(2 * 4 + 1) * 2..][..2]);
        Rgb565::GREEN.encode(&mut fb[(0 * 4 + 3) * 2..][..2]);
        fb
    }

    #[test]
    fn read_pixel_round_trips_the_write_encoding() {
        let fb = fb_4x4();
        assert_eq!(
            read_pixel_from::<Rgb565>(&fb, 4, 4, Point::new(1, 2)),
            Some(Rgb565::RED)
        );
        assert_eq!(
            read_pixel_from::<Rgb565>(&fb, 4, 4, Point::new(3, 0)),
            Some(Rgb565::GREEN)
        );
        assert_eq!(
            read_pixel_from::<Rgb565>(&fb, 4, 4, Point::new(0, 0)),
            Some(Rgb565::BLACK)
        );
    }

    #[test]
    fn read_pixel_out_of_bounds_is_none() {
        let fb = fb_4x4();
        assert_eq!(
            read_pixel_from::<Rgb565>(&fb, 4, 4, Point::new(-1, 0)),
            None
        );
        assert_eq!(read_pixel_from::<Rgb565>(&fb, 4, 4, Point::new(4, 0)), None);
        assert_eq!(read_pixel_from::<Rgb565>(&fb, 4, 4, Point::new(0, 4)), None);
    }

    #[test]
    fn read_area_fills_row_major_and_counts_in_bounds() {
        let fb = fb_4x4();
        let mut out = [Rgb565::WHITE; 4];
        // 2×2 block at (0,1): row1 = (0,1),(1,1); row2 = (0,2)black,(1,2)RED.
        let n = read_area_from::<Rgb565>(
            &fb,
            4,
            4,
            &Rectangle::new(Point::new(0, 1), Size::new(2, 2)),
            &mut out,
        );
        assert_eq!(n, 4);
        assert_eq!(
            out,
            [Rgb565::BLACK, Rgb565::BLACK, Rgb565::BLACK, Rgb565::RED]
        );
    }

    #[test]
    fn read_area_straddling_edge_counts_only_in_bounds() {
        let fb = fb_4x4();
        // Region at (3,0) size 2×2 straddles the right edge: only column x=3 is
        // in bounds, so 2 of 4 slots are written; the out-of-bounds slots keep
        // their prior value.
        let mut out = [Rgb565::WHITE; 4];
        let n = read_area_from::<Rgb565>(
            &fb,
            4,
            4,
            &Rectangle::new(Point::new(3, 0), Size::new(2, 2)),
            &mut out,
        );
        assert_eq!(n, 2);
        assert_eq!(out[0], Rgb565::GREEN); // (3,0)
        assert_eq!(out[1], Rgb565::WHITE); // (4,0) out of bounds — untouched
        assert_eq!(out[2], Rgb565::BLACK); // (3,1)
        assert_eq!(out[3], Rgb565::WHITE); // (4,1) out of bounds — untouched
    }
}
