//! The launcher's pictures: worlds, servers, packs, mods, skins, and the game's own for whatever has none.
//! Threads read and shrink them, so the screen never waits: a picture is there a moment after it is first
//! drawn.
use super::shelf;
use crate::hud::{TextureFlags, decode_image_bytes, pictures::Picture};
use crate::{packs, skins};
use horizon_assets::resource_source::ResourceSource;
use horizon_mod_package::Package;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// As many as are read at once: one slow address doesn't keep the others.
const READERS: usize = 4;
/// The largest file read as a picture.
const MAX_BYTES: u64 = 8 << 20;
/// The longest side kept, for a picture that fills the screen and for an icon.
const LARGE: u32 = 1024;
const SMALL: u32 = 256;

/// The title screen's surroundings, where the sky is in them.
pub const PANORAMA: Art = Art::Game("gui/title/background/panorama_0");
/// How much lighter it is here ([`light`]).
const LIT: f32 = 0.62;
/// How light a world's picture is at least on the whole, and the most that is done for it.
const DAY: f32 = 0.33;
const DARKEST: f32 = 0.42;

/// Where a picture is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Art {
    /// A texture of the game, by its name below `textures`.
    Game(&'static str),
    File(PathBuf),
    /// A resource or shader pack's own.
    Pack(PathBuf),
    Mod(PathBuf),
    Web(String),
    /// A server's, as `servers.dat` keeps it.
    Encoded(String),
    /// A skin's file.
    Skin(Arc<[u8]>),
}

type Found = (Art, Option<Arc<Picture>>);

pub struct Gallery {
    ask: Sender<Art>,
    told: Receiver<Found>,
    /// `None` until it is read, or if it can't be.
    known: RefCell<HashMap<Art, Option<Arc<Picture>>>>,
}

impl Gallery {
    /// `game` has the game's own textures.
    pub fn new(game: Option<ResourceSource>) -> Self {
        let (ask, asked) = channel();
        let (tell, told) = channel();
        let asked = Arc::new(Mutex::new(asked));
        for _ in 0..READERS {
            let (asked, tell, game) = (asked.clone(), tell.clone(), game.clone());
            std::thread::spawn(move || {
                loop {
                    let next = asked.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    let Ok(art) = next else { return };
                    let picture = read(&art, game.as_ref());
                    if tell.send((art, picture)).is_err() {
                        return;
                    }
                }
            });
        }
        Self {
            ask,
            told,
            known: RefCell::default(),
        }
    }

    pub fn get(&self, art: &Art) -> Option<Arc<Picture>> {
        let mut known = self.known.borrow_mut();
        if let Some(picture) = known.get(art) {
            return picture.clone();
        }
        known.insert(art.clone(), None);
        let _ = self.ask.send(art.clone());
        None
    }

    /// Whether there is something new to draw.
    pub fn arrived(&self) -> bool {
        let mut known = self.known.borrow_mut();
        let mut any = false;
        for (art, picture) in self.told.try_iter() {
            any |= picture.is_some();
            known.insert(art, picture);
        }
        any
    }
}

fn read(art: &Art, game: Option<&ResourceSource>) -> Option<Arc<Picture>> {
    let bytes = match art {
        Art::Game(name) => game?
            .read(&format!("assets/minecraft/textures/{name}.png"))
            .ok()?,
        Art::File(path) => {
            let small = path.metadata().ok()?.len() <= MAX_BYTES;
            small.then(|| std::fs::read(path).ok())??
        }
        Art::Pack(path) => {
            let source = if path.is_dir() {
                packs::Source::Dir(path.clone())
            } else {
                packs::Source::Zip(path.clone())
            };
            let source = source.open().ok()?;
            let icon = |name| source.read_limited(name, MAX_BYTES).ok();
            icon("pack.png").or_else(|| icon("icon.png"))?
        }
        Art::Mod(path) => Package::read(path).ok()?.icon?.bytes().to_vec(),
        Art::Web(url) => shelf::fetch(url, MAX_BYTES, &|_| true).ok()?,
        Art::Encoded(text) => skins::base64_decode(text)?,
        Art::Skin(bytes) => {
            let rgba = skins::read_skin(bytes).ok()?;
            return Some(Picture::new(64, 64, rgba, TextureFlags::default()));
        }
    };
    let (w, h, mut rgba) = decode_image_bytes(&bytes).ok()?;
    match art {
        // Made to stand behind white words: as a room to be in it is dark.
        &PANORAMA => light(&mut rgba, LIT),
        Art::File(_) => {
            let power = daylight(&rgba);
            light(&mut rgba, power);
        }
        _ => {}
    }
    // The game's blocks and items are pixels, and stay so.
    let blur = w > 32;
    let most = match art {
        Art::Game(_) | Art::File(_) => LARGE,
        _ => SMALL,
    };
    let (w, h, rgba) = shrunk(w, h, rgba, most);
    Some(Picture::new(w, h, rgba, TextureFlags { blur, clamp: true }))
}

/// The power that makes a world seen at night or in a cave as light as one by day, as far as that goes.
fn daylight(rgba: &[u8]) -> f32 {
    let sum: u64 = (rgba.as_chunks::<4>().0.iter())
        .map(|p| p[..3].iter().map(|&c| u64::from(c)).sum::<u64>())
        .sum();
    let mean = sum as f32 / (rgba.len() as f32 / 4.0 * 3.0 * 255.0);
    if mean >= DAY {
        return 1.0;
    }
    (DAY.ln() / mean.max(0.001).ln()).max(DARKEST)
}

/// Every colour to a power: one below 1 lifts the dark parts most.
fn light(rgba: &mut [u8], power: f32) {
    let lit = |c: usize| ((c as f32 / 255.0).powf(power) * 255.0).round() as u8;
    let lit: [u8; 256] = std::array::from_fn(lit);
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for c in &mut pixel[..3] {
            *c = lit[usize::from(*c)];
        }
    }
}

/// No side longer than `most`: each pixel the mean of those it stands for, as there are no mipmaps.
fn shrunk(w: u32, h: u32, rgba: Vec<u8>, most: u32) -> (u32, u32, Vec<u8>) {
    let by = w.max(h).div_ceil(most) as usize;
    if by <= 1 {
        return (w, h, rgba);
    }
    let (from, to_w, to_h) = (
        w as usize,
        (w as usize / by).max(1),
        (h as usize / by).max(1),
    );
    let mut out = Vec::with_capacity(to_w * to_h * 4);
    for y in 0..to_h {
        for x in 0..to_w {
            let mut sum = [0u32; 4];
            let mut count = 0;
            for sy in y * by..((y + 1) * by).min(h as usize) {
                for sx in x * by..((x + 1) * by).min(from) {
                    let pixel = &rgba[(sy * from + sx) * 4..][..4];
                    let alpha = u32::from(pixel[3]);
                    for (sum, &c) in sum.iter_mut().zip(&pixel[..3]) {
                        *sum += u32::from(c) * alpha;
                    }
                    sum[3] += alpha;
                    count += 1;
                }
            }
            let alpha = sum[3].max(1);
            out.extend([sum[0] / alpha, sum[1] / alpha, sum[2] / alpha].map(|c| c as u8));
            out.push((sum[3] / count) as u8);
        }
    }
    (to_w as u32, to_h as u32, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_is_lit_and_a_day_left_alone() {
        let lit = |c: u8| {
            let mut rgba = [c, c, c, 255].repeat(4);
            let power = daylight(&rgba);
            light(&mut rgba, power);
            assert_eq!(rgba[3], 255);
            rgba[0]
        };
        assert_eq!(lit(130), 130);
        assert!((70..=90).contains(&lit(40)), "{}", lit(40));
        assert_eq!(lit(0), 0);
    }

    #[test]
    fn a_large_picture_keeps_its_colours_and_shape() {
        // Red beside clear black, twice as wide as high: the clear half doesn't darken it.
        let row = [
            [255, 0, 0, 255],
            [0, 0, 0, 0],
            [0, 0, 255, 255],
            [0, 0, 255, 255],
        ];
        let rgba = [row, row].concat().concat();
        let (w, h, out) = shrunk(4, 2, rgba, 2);
        assert_eq!((w, h), (2, 1));
        assert_eq!(out, [255, 0, 0, 127, 0, 0, 255, 255]);
    }
}
