//! A picture or a short film of the office, to paste somewhere else. Here is only how these files are
//! made; the buttons and the clipboard are in `src/window.rs`.

use crate::draw::{Canvas, Rgb, mix};
use crate::office::{Plan, Style};

/// What the office shows at one moment.
pub struct Shot {
    pub px: Vec<Rgb>,
    size: (i32, i32),
    /// Pixels of it for each pixel of the screen.
    scale: f32,
    /// Pixels of it for each unit.
    fine: f32,
    style: Style,
}

impl Shot {
    /// `px` gives its memory: a film would ask macOS for a lot of it, again and again.
    pub fn of(c: &Canvas, plan: &Plan, mut px: Vec<Rgb>) -> Self {
        px.clone_from(&c.px);
        Self { px, size: c.size(), scale: c.fine / plan.zoom, fine: c.fine, style: plan.style }
    }

    /// A file with `w` by `h` pixels of the screen. As macOS does it in the window: it scales a picture that has
    /// fewer pixels. Large pixels stay sharp.
    pub fn png(&self, (w, h): (i32, i32)) -> std::io::Result<Vec<u8>> {
        let (wide, high) = self.size;
        let at = |v: i32, most: i32| {
            let v = ((v as f32 + 0.5) * self.scale - 0.5).max(0.0);
            let v = if self.style == Style::Pixel { (v + 0.5).floor() } else { v };
            ((v as i32).min(most - 1), (v as i32 + 1).min(most - 1), v.fract())
        };
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                let ((left, right, a), (top, end, b)) = (at(x, wide), at(y, high));
                let px = |x: i32, y: i32| self.px[(y * wide + x) as usize];
                let p = mix(mix(px(left, top), px(right, top), a), mix(px(left, end), px(right, end), a), b);
                rgb.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
        }
        let mut file = vec![];
        let mut png = png::Encoder::new(&mut file, w as u32, h as u32);
        png.set_color(png::ColorType::Rgb);
        png.write_header().and_then(|mut p| p.write_image_data(&rgb)).map_err(std::io::Error::other)?;
        Ok(file)
    }
}

#[cfg(any(target_os = "macos", test))]
pub use film::Film;

#[cfg(any(target_os = "macos", test))]
mod film {
    use super::*;

    /// A film is not wider than this: a file of some megabytes, that you can still send.
    const WIDE: f32 = 2560.0;
    /// The number of the colour for "the same as in the picture before".
    const SAME: u8 = 255;
    /// So many pixels next to each other make one colour together that the file does not have.
    const MIX: usize = 8;

    /// A film that loops. It keeps only what changes, and makes the file at the end.
    #[derive(Default)]
    pub struct Film {
        size: (usize, usize),
        /// The last picture, and the memory of the one before it.
        now: Vec<Rgb>,
        spare: Vec<Rgb>,
        all: Vec<Step>,
    }

    /// The pixels that are new in a picture.
    struct Step {
        /// In seconds.
        at: f32,
        /// Where a row of new pixels starts, and how long it is.
        runs: Vec<(usize, usize)>,
        px: Vec<Rgb>,
    }

    impl Film {
        /// One more picture, of a window with this size.
        pub fn add(&mut self, shot: &Shot, (w, h): (i32, i32), at: f32) {
            let most = WIDE.min(w as f32);
            let (w, h) = (w as f32 * shot.scale, h as f32 * shot.scale);
            // Pixels of the shot for each pixel of the film. A large pixel gets a whole number of them.
            let ratio = match shot.style {
                Style::Pixel => shot.fine / (most * shot.fine / w).floor().max(1.0),
                _ => (w / WIDE).max(shot.scale.min(1.0)),
            };
            if self.all.is_empty() {
                self.size = [w, h].map(|v| ((v / ratio + 0.01) as usize).clamp(1, u16::MAX as usize)).into();
            }
            let mut new = std::mem::take(&mut self.spare);
            new.clear();
            smaller(shot, self.size, ratio, &mut new);
            let mut step = Step { at, runs: vec![], px: vec![] };
            if self.all.is_empty() {
                (step.runs, step.px) = (vec![(0, new.len())], new.clone());
            } else {
                for (n, (&p, _)) in new.iter().zip(&self.now).enumerate().filter(|(_, (new, old))| new != old) {
                    match step.runs.last_mut() {
                        Some((from, long)) if *from + *long == n => *long += 1,
                        _ => step.runs.push((n, 1)),
                    }
                    step.px.push(p);
                }
            }
            self.spare = std::mem::replace(&mut self.now, new);
            self.all.push(step);
        }

        /// The file. `end` is the time at which the last picture goes away.
        pub fn gif(self, end: f32) -> Vec<u8> {
            let colours = Colours::of(&self.all);
            let (wide, high) = self.size;
            let mut out = b"GIF89a".to_vec();
            let two = |v: usize| (v as u16).to_le_bytes();
            out.extend([two(wide), two(high)].concat());
            out.extend([0xF7, 0, 0]); // 256 colours for all pictures.
            out.extend(colours.all.iter().flatten());
            out.extend(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\0\0\0"); // Again and again.
            let mut shown = vec![SAME; wide * high];
            let mut parts = vec![];
            for step in &self.all {
                let places = step.runs.iter().flat_map(|&(from, long)| from..from + long);
                let (mut new, [mut left, mut top, mut right, mut low]) = (vec![], [wide, high, 0, 0]);
                for (n, &p) in places.zip(&step.px) {
                    let (x, y) = (n % wide, n / wide);
                    let number = colours.number(p, x, y);
                    if shown[n] != number {
                        shown[n] = number;
                        new.push((n as u32, number));
                        (left, top, right, low) = (left.min(x), top.min(y), right.max(x + 1), low.max(y + 1));
                    }
                }
                if left < right {
                    let mut part = vec![SAME; (right - left) * (low - top)];
                    new.iter().for_each(|&(n, number)| {
                        let (x, y) = (n as usize % wide, n as usize / wide);
                        part[(y - top) * (right - left) + x - left] = number;
                    });
                    parts.push(([left, top, right - left, low - top], pack(&part), step.at));
                }
            }
            let ends: Vec<f32> = parts.iter().skip(1).map(|p: &(_, Vec<u8>, f32)| p.2).chain([end]).collect();
            for ((place, part, at), end) in parts.iter().zip(ends) {
                let hundredths = |t: f32| (t * 100.0).round() as usize;
                out.extend([0x21, 0xF9, 4, 0x05]); // It has a colour for "the same", and it stays.
                out.extend(two(hundredths(end).saturating_sub(hundredths(*at)).max(2)));
                out.extend([SAME, 0, 0x2C]);
                place.iter().for_each(|&v| out.extend(two(v)));
                out.extend([0, 8]);
                for block in part.chunks(255) {
                    out.push(block.len() as u8);
                    out.extend(block);
                }
                out.push(0);
            }
            out.push(0x3B);
            out
        }
    }

    /// The same picture with fewer pixels: each one is the mean of `ratio` by `ratio` old ones.
    fn smaller(shot: &Shot, (w, h): (usize, usize), ratio: f32, out: &mut Vec<Rgb>) {
        let (wide, high) = (shot.size.0 as usize, shot.size.1 as usize);
        if shot.style == Style::Pixel || ratio == 1.0 {
            let at = |v: usize, most: usize| (((v as f32 + 0.5) * ratio) as usize).min(most - 1);
            return out.extend((0..h).flat_map(|y| (0..w).map(move |x| shot.px[at(y, high) * wide + at(x, wide)])));
        }
        // The old pixels below each new one, and how much each of them counts.
        let below = |v: usize, most: usize| {
            let (from, to) = (v as f32 * ratio, (v + 1) as f32 * ratio);
            (from as usize..(to.ceil() as usize).min(most)).map(move |n| {
                let part = to.min(n as f32 + 1.0) - from.max(n as f32);
                (n, part.max(0.0) / ratio)
            })
        };
        let add = |sum: [f32; 3], c: [f32; 3], part: f32| [0, 1, 2].map(|n| sum[n] + c[n] * part);
        let columns: Vec<Vec<_>> = (0..w).map(|x| below(x, wide).collect()).collect();
        let mut row = vec![[0.0; 3]; wide];
        for y in 0..h {
            row.fill([0.0; 3]);
            for (n, part) in below(y, high) {
                let line = &shot.px[n * wide..(n + 1) * wide];
                row.iter_mut().zip(line).for_each(|(sum, &p)| *sum = add(*sum, parts(p).map(f32::from), part));
            }
            out.extend(columns.iter().map(|column| {
                let c = column.iter().fold([0.0; 3], |sum, &(n, part)| add(sum, row[n], part));
                c.into_iter().fold(0xFF, |rgb, v| rgb << 8 | (v + 0.5) as u32)
            }));
        }
    }

    fn parts(p: Rgb) -> [u8; 3] {
        [(p >> 16) as u8, (p >> 8) as u8, p as u8]
    }

    /// Colours that are almost the same have the same number: seven bits for each of red, green and blue.
    fn bin(p: Rgb) -> usize {
        parts(p).into_iter().fold(0, |n, v| n << 7 | v as usize >> 1)
    }

    /// The best 255 colours for all pictures together.
    struct Colours {
        all: [[u8; 3]; 256],
        /// For each `bin` its place in `mixes`.
        place: Vec<u32>,
        /// The colours that look like this one together, from dark to light.
        mixes: Vec<[u8; MIX]>,
    }

    impl Colours {
        fn of(steps: &[Step]) -> Self {
            struct Group {
                colours: Vec<([f32; 3], f32)>,
                mean: [f32; 3],
                /// Where the colours differ the most: red, green or blue, and how much.
                widest: (usize, f32),
            }
            let group = |colours: Vec<([f32; 3], f32)>| {
                let total: f32 = colours.iter().map(|c| c.1).sum();
                let mean = [0, 1, 2].map(|n| colours.iter().map(|(c, much)| c[n] * much).sum::<f32>() / total);
                let wide = |n: usize| colours.iter().map(|(c, much)| (c[n] - mean[n]).powi(2) * much).sum::<f32>();
                let widest = (0..3).map(|n| (n, wide(n))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                Group { colours, mean, widest }
            };
            // How many pixels each bin has, and the sum of their colours.
            let (mut place, mut bins) = (vec![u32::MAX; 1 << 21], Vec::<(u64, [u64; 3])>::new());
            for &p in steps.iter().flat_map(|s| &s.px) {
                let at = &mut place[bin(p)];
                if *at == u32::MAX {
                    *at = bins.len() as u32;
                    bins.push((0, [0; 3]));
                }
                let (much, sum) = &mut bins[*at as usize];
                *much += 1;
                sum.iter_mut().zip(parts(p)).for_each(|(sum, v)| *sum += v as u64);
            }
            let means: Vec<[f32; 3]> = bins.iter().map(|(much, sum)| sum.map(|v| v as f32 / *much as f32)).collect();
            // Less than the number of pixels: a small bright thing also gets its colours, next to a large wall.
            let weights = bins.iter().map(|(much, _)| (*much as f32).powf(0.7));
            let mut groups = vec![group(means.iter().copied().zip(weights).collect())];
            while groups.len() < SAME as usize {
                let (n, most) = groups.iter().enumerate().max_by(|a, b| a.1.widest.1.total_cmp(&b.1.widest.1)).unwrap();
                let (axis, middle) = (most.widest.0, most.mean[most.widest.0]);
                let (low, high): (Vec<_>, Vec<_>) = most.colours.iter().partition(|(c, _)| c[axis] <= middle);
                if low.is_empty() || high.is_empty() {
                    break; // Each colour has its own place.
                }
                groups[n] = group(low);
                groups.push(group(high));
            }
            let mut all = [[0; 3]; 256];
            all.iter_mut().zip(&groups).for_each(|(c, g)| *c = g.mean.map(|v| v.round() as u8));
            let real: Vec<[f32; 3]> = all[..groups.len()].iter().map(|c| c.map(f32::from)).collect();
            let light = |n: u8| real[n as usize].iter().zip([5.0, 9.0, 2.0]).map(|(v, part)| v * part).sum::<f32>();
            let mix = |goal: &[f32; 3]| {
                // Each next colour makes good what the ones before it did wrong.
                let mut wrong = [0.0; 3];
                let mut mix = [0; MIX].map(|_| {
                    let want = [0, 1, 2].map(|i| goal[i] + wrong[i]);
                    let far = |c: &[f32; 3]| (0..3).map(|i| (c[i] - want[i]).powi(2)).sum::<f32>();
                    let best = real.iter().map(far).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
                    wrong = [0, 1, 2].map(|i| want[i] - real[best][i]);
                    best as u8
                });
                mix.sort_by(|&a, &b| light(a).total_cmp(&light(b)));
                mix
            };
            Self { all, place, mixes: means.iter().map(mix).collect() }
        }

        /// The colour for this pixel. At the same place it is always the same one, so that nothing flickers.
        fn number(&self, p: Rgb, x: usize, y: usize) -> u8 {
            let noise = (52.982_918 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract()).fract();
            self.mixes[self.place[bin(p)] as usize][(noise * MIX as f32) as usize]
        }
    }

    /// The LZW of a GIF, for numbers of 8 bits.
    fn pack(px: &[u8]) -> Vec<u8> {
        const CLEAR: u16 = 256;
        let (mut out, mut bits, mut held) = (vec![], 0_u32, 0);
        let mut put = |code: u16, size: u32| {
            bits |= (code as u32) << held;
            held += size;
            while held >= 8 {
                out.push(bits as u8);
                (bits, held) = (bits >> 8, held - 8);
            }
        };
        // For a code and the next number: the code of both together, or 0.
        let mut known = vec![[0_u16; 256]; 4096];
        let (mut next, mut size) = (CLEAR + 2, 9);
        put(CLEAR, size);
        let mut code = px[0] as u16;
        for &p in &px[1..] {
            match known[code as usize][p as usize] {
                0 => {
                    put(code, size);
                    if next == 4096 {
                        put(CLEAR, size);
                        known.fill([0; 256]);
                        (next, size) = (CLEAR + 2, 9);
                    } else {
                        // The reader learns a code one step later.
                        size += (next == 1 << size) as u32;
                        known[code as usize][p as usize] = next;
                        next += 1;
                    }
                    code = p as u16;
                }
                both => code = both,
            }
        }
        put(code, size);
        size += (next == 1 << size && size < 12) as u32;
        put(CLEAR + 1, size);
        put(0, 7); // The rest of the last byte.
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// What a reader of `pack` gets.
        fn unpack(bytes: &[u8]) -> Vec<u8> {
            let (mut out, mut at, mut size) = (vec![], 0, 9);
            let mut all: Vec<Vec<u8>> = vec![];
            let mut last: Option<Vec<u8>> = None;
            loop {
                let code = (0..size).fold(0, |c, n| c | (bytes[(at + n) / 8] as usize >> ((at + n) % 8) & 1) << n);
                at += size;
                match code {
                    256 => {
                        all = (0..258).map(|n| vec![n as u8]).collect();
                        (size, last) = (9, None);
                        continue;
                    }
                    257 => {
                        assert!(bytes.len() * 8 - at < 8, "nothing after the end");
                        return out;
                    }
                    _ => {}
                }
                if let Some(mut new) = last.filter(|_| all.len() < 4096) {
                    new.push(all.get(code).unwrap_or(&new)[0]);
                    all.push(new);
                    size += (all.len() == 1 << size && size < 12) as usize;
                }
                out.extend(&all[code]);
                last = Some(all[code].clone());
            }
        }

        #[test]
        fn a_reader_gets_the_same_numbers() {
            let mut seed = 7_u32;
            let mut random = || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as u8
            };
            // Each length, so that the end comes at each step of the sizes; and enough to start again.
            let noise: Vec<u8> = (0..20_000).map(|_| random()).collect();
            for long in (1..1200).chain([3830, 3837, 3838, 3839, 3840, 3841, 3842, 20_000]) {
                assert_eq!(unpack(&pack(&noise[..long])), noise[..long], "{long} numbers");
            }
            let calm: Vec<u8> = (0..200_000).map(|n| (n / 700 % 9) as u8).collect();
            assert_eq!(unpack(&pack(&calm)), calm);
            assert!(pack(&calm).len() < calm.len() / 50);
        }

        #[test]
        fn a_film_has_only_what_changes() {
            let shot = |spot: Rgb| {
                let mut px = vec![0xFF203040; 40 * 20];
                px[5 * 40 + 7] = spot;
                Shot { px, size: (40, 20), scale: 1.0, fine: 1.0, style: Style::Studio }
            };
            let mut film = Film::default();
            for (spot, at) in [(0xFF203040, 0.0), (0xFF203040, 0.1), (0xFFF0C040, 0.2), (0xFFF0C040, 0.3)] {
                film.add(&shot(spot), (40, 20), at);
            }
            let gif = film.gif(0.5);
            assert_eq!(gif[..10], *b"GIF89a\x28\0\x14\0");
            let heads: Vec<_> = gif.windows(19).filter(|w| w.starts_with(&[0x21, 0xF9, 4, 5])).collect();
            let times: Vec<_> = heads.iter().map(|w| w[4]).collect();
            assert_eq!(times, [20, 30], "a picture that is the same makes the one before longer");
            assert_eq!(heads[1][8..], [0x2C, 7, 0, 5, 0, 1, 0, 1, 0, 0, 8], "one pixel");
        }

        #[test]
        fn colours_next_to_each_other_make_the_right_one() {
            // Many more colours than a file can have.
            let px: Vec<Rgb> = (0..256 * 256).map(|n| 0xFF000000 | (n % 256) << 16 | (n / 256) << 8 | 90).collect();
            let colours = Colours::of(&[Step { at: 0.0, runs: vec![(0, px.len())], px: px.clone() }]);
            let (mut far, mut count) = (0.0, 0.0);
            for &p in px.iter().step_by(37) {
                let mut sum = [0.0; 3];
                for (x, y) in (0..256).map(|n| (n % 16, n / 16)) {
                    let c = colours.all[colours.number(p, x, y) as usize];
                    sum.iter_mut().zip(c).for_each(|(sum, v)| *sum += f32::from(v) / 256.0);
                }
                far += sum.iter().zip(parts(p)).map(|(a, b)| (a - f32::from(b)).abs()).sum::<f32>() / 3.0;
                count += 1.0;
            }
            assert!(far / count < 1.5, "{} from the real colour", far / count);
        }

        #[test]
        fn a_large_window_gives_a_small_film() {
            let of = |size: (i32, i32), (scale, fine), style, window| {
                let shot = Shot { px: vec![0xFF808080; (size.0 * size.1) as usize], size, scale, fine, style };
                let mut film = Film::default();
                film.add(&shot, window, 0.0);
                assert!(film.now.iter().all(|&p| p == 0xFF808080), "the mean of one colour is that colour");
                film.size
            };
            assert_eq!(of((2560, 1520), (1.0, 3.4), Style::Studio, (2560, 1520)), (2560, 1520));
            assert_eq!(of((3456, 2160), (1.0, 3.7), Style::Studio, (3456, 2160)), (2560, 1600));
            assert_eq!(of((640, 480), (1.0, 2.0), Style::Studio, (640, 480)), (640, 480));
            // 400 units of 6.4 pixels: six pixels for each unit.
            assert_eq!(of((400, 238), (1.0 / 6.4, 1.0), Style::Pixel, (2560, 1520)), (2400, 1425));
        }
    }
}
