//! The night garden behind the first page, painted pixel by pixel and always moving.

use super::{BAYER, Dice, mix};
use slint::{Rgb8Pixel, SharedPixelBuffer};

/// How many pixels of the window one pixel of the drawing takes.
pub const PIXEL: f32 = 3.0;
const NIGHT: u32 = 0x150C28;
const SKY: [u32; 8] = [0x150B2C, 0x1E1040, 0x2C1659, 0x432074, 0x63308F, 0x8C43A3, 0xB85DB0, 0xE084B9];
/// Where the land has nothing and the sky shows.
const CLEAR: u32 = u32::MAX;

struct Star {
    x: i32,
    y: i32,
    phase: f32,
    big: bool,
}

struct Cloud {
    x: f32,
    y: i32,
    width: i32,
    speed: f32,
}

struct Petal {
    x: f32,
    y: f32,
    speed: f32,
    sway: f32,
    color: u32,
}

struct Firefly {
    x: f32,
    y: f32,
    phase: f32,
}

pub struct Scene {
    width: i32,
    height: i32,
    /// The sky with the moon, what is far away in front of it, and what is near.
    sky: Vec<u32>,
    far: Vec<u32>,
    near: Vec<u32>,
    /// How dark each pixel gets behind the words, from 0 to 1.
    shade: Vec<f32>,
    frame: Vec<u32>,
    stars: Vec<Star>,
    clouds: Vec<Cloud>,
    windows: Vec<(i32, i32)>,
    petals: Vec<Petal>,
    fireflies: Vec<Firefly>,
    horizon: i32,
    moon: (i32, i32),
    cat: i32,
    chimney: (i32, i32),
}

impl Scene {
    /// `width` and `height` are in pixels of the drawing.
    pub fn new(width: i32, height: i32) -> Self {
        let size = (width * height) as usize;
        let mut scene = Self {
            width,
            height,
            sky: vec![0; size],
            far: vec![CLEAR; size],
            near: vec![CLEAR; size],
            shade: vec![0.0; size],
            frame: vec![0; size],
            stars: Vec::new(),
            clouds: Vec::new(),
            windows: Vec::new(),
            petals: Vec::new(),
            fireflies: Vec::new(),
            horizon: height * 72 / 100,
            moon: (width * 73 / 100, (height * 27 / 100).max(20)),
            cat: width * 61 / 100 + 14,
            chimney: (0, 0),
        };
        scene.build();
        scene
    }

    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    fn build(&mut self) {
        let mut dice = Dice::new(27);
        let (width, height, horizon, (moon_x, moon_y)) = (self.width, self.height, self.horizon, self.moon);
        for y in 0..height {
            for x in 0..width {
                let distance = (((x - moon_x).pow(2) + (y - moon_y).pow(2)) as f32).sqrt();
                let level = (y as f32 / horizon as f32).min(1.0).powf(1.35) * (SKY.len() - 1) as f32 + (1.7 * (1.0 - distance / 52.0)).max(0.0);
                let up = level.fract() > (BAYER[((y & 3) * 4 + (x & 3)) as usize] as f32 + 0.5) / 16.0;
                self.sky[(y * width + x) as usize] = SKY[(level as usize + usize::from(up)).min(SKY.len() - 1)];

                // The words of the page stay readable, and the garden ends without a line.
                let (left, below) = (x as f32 * PIXEL / 620.0, (height - y) as f32 * PIXEL / 70.0);
                let side = if left < 0.5 { 0.9 - 0.5 * left } else { (1.0 - left).max(0.0) * 1.3 };
                self.shade[(y * width + x) as usize] = 1.0 - (1.0 - side) * below.min(1.0);
            }
        }
        for _ in 0..width * horizon / 330 {
            let (x, y) = (dice.below(width), dice.below(horizon * 7 / 10));
            if (x - moon_x).abs() >= 22 || (y - moon_y).abs() >= 22 {
                self.stars.push(Star { x, y, phase: dice.part() * 60.0, big: dice.below(9) == 0 });
            }
        }
        // A square moon, as it should be.
        let boxes = [(-11, -11, 22, 22, 0xFFF0CB), (-11, 7, 22, 4, 0xF6D3B4), (7, -11, 4, 22, 0xF6D3B4), (-7, -6, 5, 4, 0xF3C9B4), (1, 0, 5, 5, 0xF3C9B4), (-5, 4, 3, 2, 0xF3C9B4), (3, -8, 3, 2, 0xF3C9B4)];
        for (x, y, w, h, color) in boxes {
            fill(&mut self.sky, width, moon_x + x, moon_y + y, w, h, color);
        }
        for at in 0..6 {
            let y = horizon * (14 + dice.below(46)) / 100;
            self.clouds.push(Cloud { x: (at as f32 + dice.part()) * (width + 80) as f32 / 6.0, y, width: 26 + dice.below(38), speed: 0.05 + dice.part() * 0.09 });
        }

        self.ridge(horizon - 25, 21.0, 0.021, 4, 0x6B3596, 0x7E43A8);
        self.ridge(horizon - 12, 14.0, 0.034, 3, 0x45226F, 0x57308A);
        for x in 0..width {
            let top = self.ground(x);
            for y in top..height {
                let color = if y < top + 2 {
                    0x7C4BC4
                } else if y < top + 4 {
                    0x5B33A0
                } else if (x / 3 + y / 3) % 7 == 0 {
                    0x2A1650
                } else {
                    0x22113F
                };
                self.put(x, y, color);
            }
            if dice.below(5) == 0 {
                self.put(x, top - 1, 0x9C6BE0);
            }
            if dice.below(26) == 0 {
                self.put(x, top - 1, 0x6F41B5);
                self.put(x, top - 2, if dice.below(2) == 0 { 0xFFB3DD } else { 0xFFE9B8 });
            }
        }
        self.house(width * 56 / 100);
        self.tree(width * 90 / 100, 24, &mut dice);
        self.tree(width * 79 / 100, 15, &mut dice);
        self.tree(width * 46 / 100, 13, &mut dice);
        self.lantern(width * 66 / 100);
        for _ in 0..width / 9 {
            let color = if dice.below(3) == 0 { 0xFFD3EA } else { 0xFF9BD4 };
            self.petals.push(Petal { x: dice.part() * width as f32, y: dice.part() * height as f32, speed: 0.25 + dice.part() * 0.45, sway: dice.part() * 6.0, color });
        }
        for _ in 0..width / 30 {
            let x = width as f32 * (0.4 + dice.part() * 0.6);
            self.fireflies.push(Firefly { x, y: height as f32 * 0.86 - 4.0 - dice.part() * 16.0, phase: dice.part() * 40.0 });
        }
    }

    fn put(&mut self, x: i32, y: i32, color: u32) {
        fill(&mut self.near, self.width, x, y, 1, 1, color);
    }

    fn block(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        fill(&mut self.near, self.width, x, y, w, h, color);
    }

    fn ground(&self, x: i32) -> i32 {
        let x = x as f32;
        self.height * 86 / 100 + ((x * 0.027).sin() * 2.4 + (x * 0.011 + 2.0).sin() * 3.0).round() as i32 / 2 * 2
    }

    fn ridge(&mut self, base: i32, size: f32, wave: f32, block: i32, color: u32, light: u32) {
        for x in 0..self.width {
            let k = (x / block * block) as f32 * wave;
            let rise = ((k.sin() * 0.5 + (k * 2.3 + 1.7).sin() * 0.3 + (k * 0.37 + 4.0).sin() * 0.4) * size) as i32;
            let top = base - rise / block * block;
            fill(&mut self.far, self.width, x, top, 1, self.horizon - top, color);
            fill(&mut self.far, self.width, x, top, 1, 2.min(self.horizon - top), light);
        }
    }

    fn tree(&mut self, x: i32, size: i32, dice: &mut Dice) {
        let (ground, trunk) = (self.ground(x) + 1, (size / 5).max(3));
        let top = ground - size * 2;
        self.block(x - trunk / 2, top + size / 2, trunk, ground - top - size / 2, 0x4A2447);
        self.block(x - trunk / 2, top + size / 2, 1, ground - top - size / 2, 0x6E3A63);
        let leaves = [0xB9468F, 0xDB64AC, 0xF389C6, 0xFFB5DE];
        let cell = (size / 5).max(3);
        for j in -2..=3 {
            for i in -4..=3 {
                if (i as f32 + 0.5).abs() / 4.2 + (j as f32).abs() / 4.0 > 1.12 {
                    continue;
                }
                let shade = (2 - j - i32::from(i >= 0) + dice.below(2)).clamp(0, 3);
                let (left, up) = (x + i * cell, top + (j + 2) * cell);
                self.block(left, up, cell, cell, leaves[shade as usize]);
                if dice.below(3) == 0 {
                    self.put(left + dice.below(cell), up + dice.below(cell), 0xFFDDF0);
                }
            }
        }
    }

    fn house(&mut self, x: i32) {
        let ground = self.ground(x + 12) + 1;
        self.block(x, ground - 17, 26, 17, 0x5A3570);
        for y in (0..17).step_by(4) {
            self.block(x, ground - 17 + y, 26, 1, 0x482A5D);
        }
        for i in 0..8 {
            self.block(x - 4 + i * 2, ground - 18 - i * 2, 34 - i * 4, 2, if i % 2 == 0 { 0x9A4590 } else { 0xB9579F });
        }
        self.block(x + 19, ground - 35, 4, 9, 0x482A5D);
        self.block(x + 10, ground - 10, 6, 10, 0x2B1540);
        self.put(x + 14, ground - 5, 0xFFE9B8);
        self.windows.extend([(x + 3, ground - 12), (x + 19, ground - 12)]);
        self.chimney = (x + 20, ground - 36);
    }

    fn lantern(&mut self, x: i32) {
        let ground = self.ground(x) + 1;
        self.block(x, ground - 15, 2, 15, 0x3A2260);
        self.block(x - 2, ground - 22, 6, 7, 0x3A2260);
        self.windows.push((x - 1, ground - 21));
    }

    /// The colour under a glow changes only a little.
    fn glow(&mut self, x: i32, y: i32, color: u32, part: f32) {
        if x >= 0 && y >= 0 && x < self.width && y < self.height {
            let pixel = &mut self.frame[(y * self.width + x) as usize];
            *pixel = mix(*pixel, color, part);
        }
    }

    /// The garden at a moment, counted in steps of 90 milliseconds.
    pub fn paint(&mut self, tick: f32) -> SharedPixelBuffer<Rgb8Pixel> {
        let (width, height, horizon) = (self.width, self.height, self.horizon);
        self.frame.copy_from_slice(&self.sky);
        self.stars(tick);
        self.shooting_star(tick);
        self.clouds(tick);
        cover(&mut self.frame, &self.far);

        // The lake keeps the moon and the last light, and the wind bends them.
        let shore = height * 86 / 100 + 4;
        for y in horizon..shore.min(height) {
            let from = ((2 * horizon - y - 1).max(0) * width) as usize;
            let bend = ((y as f32 * 1.3 + tick * 0.16).sin() * (y - horizon) as f32 * 0.09) as i32;
            for x in 0..width {
                let mirror = self.frame[from + (x + bend).clamp(0, width - 1) as usize];
                self.frame[(y * width + x) as usize] = mix(mirror, 0x241050, 0.45);
            }
        }
        for y in (horizon + 1..shore).step_by(2) {
            // Broken strips of light that widen toward the shore.
            let line = y as f32;
            let reach = 3 + (y - horizon) / 2 + (2.5 * (line * 1.7 + tick * 0.19).sin()) as i32;
            let middle = self.moon.0 + (3.0 * (line * 2.6 + tick * 0.07).sin()) as i32;
            for x in middle - reach..middle + reach {
                self.glow(x, y, 0xFFE3D6, 0.62);
            }
        }
        cover(&mut self.frame, &self.near);
        self.smoke(tick);
        self.lights(tick);
        self.cat(tick);
        self.petals(tick);

        let mut picture = SharedPixelBuffer::<Rgb8Pixel>::new(width as u32, height as u32);
        for ((to, from), shade) in picture.make_mut_slice().iter_mut().zip(&self.frame).zip(&self.shade) {
            let color = mix(*from, NIGHT, *shade);
            *to = Rgb8Pixel::new((color >> 16) as u8, (color >> 8) as u8, color as u8);
        }
        picture
    }

    fn stars(&mut self, tick: f32) {
        for at in 0..self.stars.len() {
            let Star { x, y, phase, big } = self.stars[at];
            let light = 0.55 + 0.45 * ((tick + phase) * 0.16).sin();
            self.glow(x, y, 0xFFF4E0, light);
            if big && light >= 0.6 {
                for (a, b) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    self.glow(x + a, y + b, 0xB48CF0, 0.6);
                }
            }
        }
    }

    /// One crosses the sky every ten seconds or so.
    fn shooting_star(&mut self, tick: f32) {
        const EVERY: f32 = 110.0;
        let (turn, moment) = ((tick / EVERY) as u32, tick % EVERY);
        if moment > 16.0 {
            return;
        }
        let mut dice = Dice::new(turn + 90);
        let (x, y) = (self.width as f32 * (0.35 + dice.part() * 0.5) + moment * 3.4, self.horizon as f32 * (0.06 + dice.part() * 0.3) + moment * 1.5);
        for step in 0..18 {
            let back = step as f32;
            let light = (1.0 - back / 18.0) * (1.0 - (moment - 11.0).max(0.0) / 5.0);
            self.glow((x - back * 1.1) as i32, (y - back * 0.48) as i32, 0xFFF4E0, light);
        }
    }

    fn clouds(&mut self, tick: f32) {
        let round = (self.width + 80) as f32;
        for at in 0..self.clouds.len() {
            let Cloud { x, y, width: w, speed } = self.clouds[at];
            let x = (x + tick * speed).rem_euclid(round) as i32 - 70;
            fill(&mut self.frame, self.width, x + 6, y - 3, w / 2, 3, 0x8A4FB4);
            fill(&mut self.frame, self.width, x, y, w, 4, 0x7A43A6);
            fill(&mut self.frame, self.width, x + 9, y + 4, w - 20, 2, 0x65348F);
        }
    }

    fn smoke(&mut self, tick: f32) {
        const LIFE: f32 = 48.0;
        let (x, y) = self.chimney;
        for puff in 0..6 {
            let age = (tick + puff as f32 * LIFE / 6.0) % LIFE / LIFE;
            let (left, up) = (x + (age * 9.0 + (age * 7.0 + puff as f32).sin() * 1.6) as i32, y - (age * 24.0) as i32);
            let size = 2 + (age * 3.0) as i32;
            for j in 0..size {
                for i in 0..size {
                    self.glow(left + i, up - j, 0xCDB4EA, 0.5 * (1.0 - age));
                }
            }
        }
    }

    fn lights(&mut self, tick: f32) {
        for at in 0..self.windows.len() {
            let (x, y) = self.windows[at];
            let light = if (tick / 7.0) as usize + at * 5 & 31 == 0 { 0xFFD08A } else { 0xFFE6A6 };
            fill(&mut self.frame, self.width, x, y, 4, 5, light);
            for (a, b) in [(-1, 1), (-1, 3), (4, 1), (4, 3), (1, -1), (2, 5)] {
                self.glow(x + a, y + b, 0xFFC98A, 0.45);
            }
        }
        for at in 0..self.fireflies.len() {
            let Firefly { x, y, phase } = self.fireflies[at];
            let light = ((tick + phase) * 0.11).sin();
            if light > 0.0 {
                let (x, y) = ((x + ((tick + phase) * 0.023).sin() * 9.0) as i32, (y + ((tick + phase) * 0.041).cos() * 4.0) as i32);
                self.glow(x, y, 0xFFF0A8, light);
                for (a, b) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    self.glow(x + a, y + b, 0xFFD76E, light * 0.3);
                }
            }
        }
    }

    /// The launcher's kitten sits by the lantern, blinks and moves its tail.
    fn cat(&mut self, tick: f32) {
        const BODY: [&str; 13] = [".o.....o...", "ooo...ooo..", "opooooopo..", "ooooooooo..", "oeooooeoo..", "ookwnwkoo..", ".oowwwoo...", "..ooooo....", ".ooooooo...", ".oowwwoo...", ".oowwwoo...", "ooowwwooo..", "oowowowoo.."];
        let (tick, left) = (tick as i32, self.cat);
        let top = self.ground(left + 4) + 1 - BODY.len() as i32;
        for (y, row) in BODY.iter().enumerate() {
            for (x, part) in row.bytes().enumerate() {
                let color = match part {
                    b'.' => continue,
                    b'p' | b'k' | b'n' => 0xFF9BD4,
                    b'w' => 0xF4E9FF,
                    b'e' if tick % 47 < 2 => 0x9D6EF0,
                    b'e' => 0x2B1458,
                    _ => 0xC39BFF,
                };
                self.glow(left + x as i32, top + y as i32, color, 1.0);
            }
        }
        let bend = match tick / 6 % 4 {
            0 => [0, 1, 2, 2, 2],
            2 => [0, 1, 2, 3, 4],
            _ => [0, 1, 2, 2, 3],
        };
        for (i, bend) in bend.into_iter().enumerate() {
            let color = if i == 4 { 0xF4E9FF } else { 0xA97BF2 };
            fill(&mut self.frame, self.width, left + 8 + bend, top + 11 - i as i32, 2, 1, color);
        }
    }

    fn petals(&mut self, tick: f32) {
        let (width, height) = (self.width as f32, self.height as f32);
        for at in 0..self.petals.len() {
            let Petal { x, y, speed, sway, color } = self.petals[at];
            let down = ((y + tick * speed) % height) as i32;
            let left = (x - tick * speed * 0.55 + (tick * 0.06 + sway).sin() * 4.0).rem_euclid(width) as i32;
            self.glow(left, down, color, 1.0);
            if speed > 0.5 {
                self.glow(left + 1, down, color, 1.0);
            }
        }
    }
}

fn fill(target: &mut [u32], width: i32, x: i32, y: i32, w: i32, h: i32, color: u32) {
    let (from, to) = (x.clamp(0, width), (x + w).clamp(0, width));
    let height = target.len() as i32 / width;
    if from < to {
        for y in y.max(0)..(y + h).min(height) {
            target[(y * width + from) as usize..(y * width + to) as usize].fill(color);
        }
    }
}

fn cover(frame: &mut [u32], layer: &[u32]) {
    for (to, from) in frame.iter_mut().zip(layer) {
        if *from != CLEAR {
            *to = *from;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paints_at_any_size_and_keeps_moving() {
        for (width, height) in [(8, 8), (300, 117), (368, 137), (1300, 207)] {
            let mut scene = Scene::new(width, height);
            let (first, later) = (scene.paint(0.0), scene.paint(25.0));
            assert_eq!(first.as_slice().len(), (width * height) as usize);
            assert!(first.as_bytes() != later.as_bytes());
        }
    }
}
