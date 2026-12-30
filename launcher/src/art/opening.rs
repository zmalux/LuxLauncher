//! What shows while the launcher opens: the kitten and the name come together out of pixels, then the night dissolves into the launcher.

use super::{BAYER, Dice, mix, word};
use slint::{Rgba8Pixel, SharedPixelBuffer};

pub const PIXEL: f32 = 4.0;
/// When the launcher starts to show behind it, and when nothing of it is left, in seconds.
pub const DISSOLVE: f32 = 0.95;
pub const END: f32 = 1.4;
const NIGHT: u32 = 0x150C28;
const DEEP: u32 = 0x2C1659;

struct Dot {
    from: (f32, f32),
    to: (f32, f32),
    size: i32,
    color: u32,
    start: f32,
}

pub struct Opening {
    width: i32,
    height: i32,
    back: Vec<u32>,
    dots: Vec<Dot>,
    stars: Vec<(i32, i32, f32)>,
    frame: Vec<u32>,
}

impl Opening {
    /// `width` and `height` are in pixels of the drawing.
    pub fn new(width: i32, height: i32, cat: &image::RgbaImage) -> Self {
        let mut dice = Dice::new(7);
        let (middle_x, middle_y) = (width as f32 / 2.0, height as f32 / 2.0);
        let mut back = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let away = ((x as f32 - middle_x).powi(2) + ((y as f32 - middle_y) * 1.3).powi(2)).sqrt() / (width as f32 * 0.42);
                let level = (1.0 - away).max(0.0) * 3.0;
                let up = level.fract() > (BAYER[((y & 3) * 4 + (x & 3)) as usize] as f32 + 0.5) / 16.0;
                back.push(mix(NIGHT, DEEP, (level as i32 + i32::from(up)) as f32 / 3.0));
            }
        }

        let mut dots = Vec::new();
        let mut dot = |x: f32, y: f32, size: i32, color: u32, start: f32| {
            let turn = dice.part() * std::f32::consts::TAU;
            let far = width as f32 * (0.25 + dice.part() * 0.35);
            dots.push(Dot { from: (middle_x + turn.cos() * far, middle_y + turn.sin() * far), to: (x, y), size, color, start: start + dice.part() * 0.12 });
        };
        let (left, top) = ((middle_x - cat.width() as f32 / 2.0).floor(), (middle_y - cat.height() as f32 / 2.0 - 12.0).floor());
        for (x, y, color) in cat.enumerate_pixels() {
            if color[3] > 127 {
                dot(left + x as f32, top + y as f32, 1, u32::from_be_bytes([0, color[0], color[1], color[2]]), 0.0);
            }
        }
        let rows = word("LuxLauncher");
        let (left, top) = ((middle_x - (rows[0].len() - 1) as f32).floor(), top + cat.height() as f32 + 8.0);
        for (y, row) in rows.iter().enumerate() {
            for (x, _) in row.bytes().enumerate().filter(|x| x.1 == b'#') {
                let color = mix(0xFFFFFF, 0xCDA9FF, y as f32 / 7.0);
                dot(left + x as f32 * 2.0, top + y as f32 * 2.0, 2, color, 0.12 + x as f32 / rows[0].len() as f32 * 0.22);
            }
        }
        let stars = (0..width * height / 420).map(|_| (dice.below(width), dice.below(height), dice.part() * 6.0)).collect();
        Self { width, height, frame: back.clone(), back, dots, stars }
    }

    /// The picture at a moment, in seconds. Where it is gone, the launcher shows.
    pub fn paint(&mut self, time: f32) -> SharedPixelBuffer<Rgba8Pixel> {
        let (width, height) = (self.width, self.height);
        self.frame.copy_from_slice(&self.back);
        for (x, y, phase) in &self.stars {
            let pixel = &mut self.frame[(y * width + x) as usize];
            *pixel = mix(*pixel, 0xFFF4E0, 0.35 + 0.35 * (time * 5.0 + phase).sin());
        }
        for dot in &self.dots {
            let part = ((time - dot.start) / 0.46).clamp(0.0, 1.0);
            if part <= 0.0 {
                continue;
            }
            // Fast at first, then it settles in its place.
            let eased = 1.0 - (1.0 - part).powi(4);
            let (x, y) = (dot.from.0 + (dot.to.0 - dot.from.0) * eased, dot.from.1 + (dot.to.1 - dot.from.1) * eased);
            let light = (part * 2.5).min(1.0);
            for j in 0..dot.size {
                for i in 0..dot.size {
                    let (x, y) = (x.round() as i32 + i, y.round() as i32 + j);
                    if x >= 0 && y >= 0 && x < width && y < height {
                        let pixel = &mut self.frame[(y * width + x) as usize];
                        *pixel = mix(*pixel, dot.color, light);
                    }
                }
            }
        }

        let gone = ((time - DISSOLVE) / (END - DISSOLVE)).clamp(0.0, 1.0);
        let mut picture = SharedPixelBuffer::<Rgba8Pixel>::new(width as u32, height as u32);
        let reach = ((width * width + height * height) as f32).sqrt() / 2.0;
        for (at, (to, from)) in picture.make_mut_slice().iter_mut().zip(&self.frame).enumerate() {
            let (x, y) = (at as i32 % width, at as i32 / width);
            // The middle opens first; blocks of four pixels go together.
            let away = (((x - width / 2).pow(2) + (y - height / 2).pow(2)) as f32).sqrt() / reach;
            let order = away * 0.6 + BAYER[((y / 4 & 3) * 4 + (x / 4 & 3)) as usize] as f32 / 16.0 * 0.4;
            let seen = gone <= 0.0 || order > gone * 1.05;
            *to = if seen { Rgba8Pixel::new((from >> 16) as u8, (from >> 8) as u8, *from as u8, 255) } else { Rgba8Pixel::new(0, 0, 0, 0) };
        }
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_closed_and_ends_open() {
        let mut opening = Opening::new(300, 195, &image::RgbaImage::from_pixel(32, 32, image::Rgba([1, 2, 3, 255])));
        let seen = |picture: SharedPixelBuffer<Rgba8Pixel>| picture.as_slice().iter().filter(|x| x.a > 0).count();
        assert_eq!(seen(opening.paint(0.0)), 300 * 195);
        assert_eq!(seen(opening.paint(DISSOLVE)), 300 * 195);
        assert!((1..300 * 195).contains(&seen(opening.paint(1.15))));
        assert_eq!(seen(opening.paint(END)), 0);
    }
}
