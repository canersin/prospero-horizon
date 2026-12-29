//! What the launcher shows. Drawing notes where each thing a pointer can press is, so a click lands on what
//! was seen.
use super::motion::Slot;
use super::*;
use crate::hud::{TextureFlags, pictures::Picture};
use crate::wobble::Wobble;
use std::time::Instant;

const GUTTER: f32 = 72.0;
const TOP: f32 = 36.0;
const TITLE: f32 = 52.0;
const LINE: f32 = 24.0;
const GAP: f32 = 24.0;
const ROW: f32 = 64.0;
/// A row's picture.
const THUMB: f32 = 44.0;
/// The home page's name, large buttons, and tiles.
const HERO: f32 = 60.0;
const LARGE: f32 = 52.0;
const TILE: f32 = 128.0;
/// A tile's picture, and the edge around what is in it.
const ICON: f32 = 48.0;
const EDGE: f32 = 16.0;
/// Between the home page's plates.
const APART: f32 = 14.0;
/// The plate of the player's skin.
const FIGURE: [f32; 2] = [188.0, 316.0];
/// A skin to choose, its name included.
const SKIN: f32 = 196.0;
const PETALS: usize = 36;
/// How much larger the keyboard is than in the game, which it covers.
const KEYS: f32 = 1.2;
/// How wide the home page's words are at most.
const SAID: f32 = 560.0;
/// The ring around what is in focus.
const RING: f32 = 3.0;
const PILL: f32 = 40.0;
const TAB: f32 = 40.0;
/// The face on it.
const FACE: f32 = 22.0;
/// A row's name, after its index.
const INDENT: f32 = 76.0;
/// The part of the page its list has, beside what is in focus.
const LIST: f32 = 0.6;
/// The page's colour over the picture behind it, where there is a list to read.
const VEIL: f32 = 0.56;
/// Where the home page's words and tiles stand, as dark as this from the left, the bottom and the top.
const SHADES: [f32; 3] = [0.66, 0.86, 0.5];
/// And under the words on a plate.
const PLATE: f32 = 0.56;
/// How much larger what is in focus is, and how far up a page comes.
const GROWN: f32 = 4.0;
const RISE: f32 = 22.0;
const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const CLEAR: u32 = u32::MAX;
/// A picture of a button, its clear edge included.
const HINT: f32 = 30.0;
/// The sign-in's code for a phone, its clear edge of four modules a side included.
const QR: f32 = 222.0;
const CODE: f32 = 40.0;
/// How far a download is.
const BAR: f32 = 8.0;

/// What a click does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Spot {
    Row(usize),
    /// One of the home page's buttons or tiles.
    Go(usize),
    Place(usize),
    Tab(Kind),
    Press(Button),
}

/// Left, top, width, height.
pub(super) type Area = [f32; 4];

fn label(ui: &mut Ui, [x, y, _, h]: Area, size: f32, ink: u32, text: &str) -> f32 {
    ui.text_line(Face::Medium, size, h, x, y, ink, text)
}

fn mono(ui: &mut Ui, x: f32, y: f32, line: f32, text: &str) -> f32 {
    let size = ui_theme::sizes().caption;
    ui.text_line(Face::Mono, size, line, x, y, color::muted(), text)
}

/// `text` in as many lines as it needs, at most `most`; where the next thing goes.
fn paragraph(ui: &mut Ui, x: f32, mut y: f32, width: f32, most: usize, text: &str) -> f32 {
    let size = ui_theme::sizes().body;
    let mut lines = wrap(ui, Face::Regular, size, text, width);
    if lines.len() > most {
        lines.truncate(most);
        lines[most - 1].push('…');
    }
    for line in &lines {
        ui.text_line(Face::Regular, size, LINE, x, y, color::muted(), line);
        y += LINE;
    }
    y
}

/// From the left and from the bottom into nothing, for words over a picture without a plate.
pub(super) fn shades() -> [Arc<Picture>; 2] {
    const STEPS: u32 = 256;
    let ramp = |at: u32| {
        let part = at as f32 / (STEPS - 1) as f32;
        [
            255,
            255,
            255,
            (part * part * (3.0 - 2.0 * part) * 255.0) as u8,
        ]
    };
    let flags = TextureFlags {
        blur: true,
        clamp: true,
    };
    let across = (0..STEPS).rev().flat_map(ramp).collect();
    let down = (0..STEPS).flat_map(ramp).collect();
    [
        Picture::new(STEPS, 1, across, flags),
        Picture::new(1, STEPS, down, flags),
    ]
}

/// A plate for words over a picture.
fn plate(ui: &mut Ui, [x, y, w, h]: Area) {
    let ink = color::with_alpha(color::bg(), PLATE);
    ui.rounded(x, y, w, h, ui_theme::radius_plate(), ink);
    ui.rounded(x, y, w, h, ui_theme::radius_plate(), color::raised());
}

/// The same, or in focus a lighter one with a ring around it.
fn glass(ui: &mut Ui, area: Area, focused: bool) {
    if !focused {
        return plate(ui, area);
    }
    let [x, y, w, h] = area;
    ring(ui, area);
    ui.rounded(x, y, w, h, ui_theme::radius_plate(), color::bg());
    ui.rounded(x, y, w, h, ui_theme::radius_plate(), color::hover());
}

fn larger([x, y, w, h]: Area, by: f32) -> Area {
    [x - by, y - by, w + 2.0 * by, h + 2.0 * by]
}

fn ring(ui: &mut Ui, [x, y, w, h]: Area) {
    let radius = ui_theme::radius_plate() + RING;
    let (w, h) = (w + 2.0 * RING, h + 2.0 * RING);
    ui.rounded(x - RING, y - RING, w, h, radius, color::accent());
}

/// The middle of the picture, as much as fills the area.
fn cover(ui: &mut Ui, picture: &Arc<Picture>, area: Area, radius: f32) {
    let [w, h] = picture.size().map(|side| side as f32);
    let wanted = area[2] / area[3];
    let (u, v) = match w / h {
        shape if shape > wanted => (wanted / shape, 1.0),
        shape => (1.0, shape / wanted),
    };
    let part = [
        (1.0 - u) / 2.0,
        (1.0 - v) / 2.0,
        (1.0 + u) / 2.0,
        (1.0 + v) / 2.0,
    ];
    ui.picture(picture, area, part, radius, CLEAR);
}

/// The landscape over the whole screen, a little larger than it, wandering slowly.
fn drift(ui: &mut Ui, scene: &Arc<Picture>, time: f32, whole: f32) {
    let around = |seconds: f32| (time / seconds * std::f32::consts::TAU).sin();
    let seen = 1.0 / 1.07;
    let left = (1.0 - seen) / 2.0 * (1.0 + 0.95 * around(96.0));
    let top = (1.0 - seen) / 2.0 * (1.0 + 0.8 * around(74.0));
    let all = [0.0, 0.0, ui.w, ui.h];
    ui.picture(
        scene,
        all,
        [left, top, left + seen, top + seen],
        0.0,
        color::with_alpha(CLEAR, whole),
    );
}

/// Petals of its trees on the wind, each on a way of its own.
fn petals(ui: &mut Ui, time: f32) {
    for i in 0..PETALS {
        // Parts of the golden ratio: spread out, and never in step.
        let own = |by: f32| (i as f32 * by).fract();
        let (size, sway) = (4.0 + 5.0 * own(0.618), own(0.414) * std::f32::consts::TAU);
        let speed = 0.010 + 0.003 * size;
        let across = (own(0.755) + time * speed).fract();
        let down = (own(0.570) + time * speed * 0.7).fract();
        let x = ui.w * (1.04 - 1.08 * across);
        let y = ui.h * (1.08 * down - 0.04) + 14.0 * (time * 0.9 + sway).sin();
        // As it turns it is seen from its edge.
        let turned = 0.35 + 0.65 * (time * 1.7 + sway).cos().abs();
        let ink = color::with_alpha(color::hex(0xe79ac4, 255), 0.35 + 0.4 * own(0.301));
        ui.rounded(x, y, size, size * turned, 0.0, ink);
    }
}

/// A piece of a skin, `[u, v, w, h]` in its pixels, over `area`.
fn piece(ui: &mut Ui, skin: &Arc<Picture>, area: Area, [u, v, w, h]: [f32; 4]) {
    let part = [u, v, u + w, v + h].map(|at| at / 64.0);
    ui.picture(skin, area, part, 0.0, CLEAR);
}

fn face(ui: &mut Ui, skin: &Arc<Picture>, x: f32, y: f32, size: f32) {
    piece(ui, skin, [x, y, size, size], [8.0, 8.0, 8.0, 8.0]);
    piece(ui, skin, [x, y, size, size], [40.0, 8.0, 8.0, 8.0]);
}

/// The player from the front, `height` tall around `middle`: each part, then what is worn over it. A `breath`
/// lets the head and the arms down a little, 0 to 1.
fn figure(
    ui: &mut Ui,
    skin: &Arc<Picture>,
    slim: bool,
    [middle, y, height]: [f32; 3],
    breath: f32,
) {
    let unit = height / 32.0;
    let arm = if slim { 3.0 } else { 4.0 };
    // Where it is on the player, where in the skin, and where what is over it.
    let parts = [
        ([-4.0, 0.0, 8.0, 8.0], [8.0, 8.0], [40.0, 8.0]),
        ([-4.0, 8.0, 8.0, 12.0], [20.0, 20.0], [20.0, 36.0]),
        ([-4.0 - arm, 8.0, arm, 12.0], [44.0, 20.0], [44.0, 36.0]),
        ([4.0, 8.0, arm, 12.0], [36.0, 52.0], [52.0, 52.0]),
        ([-4.0, 20.0, 4.0, 12.0], [4.0, 20.0], [4.0, 36.0]),
        ([0.0, 20.0, 4.0, 12.0], [20.0, 52.0], [4.0, 52.0]),
    ];
    for over in [false, true] {
        for (i, ([x, down, w, h], under, above)) in parts.into_iter().enumerate() {
            let down = if matches!(i, 0 | 2 | 3) {
                down + 0.4 * breath
            } else {
                down
            };
            let [u, v] = if over { above } else { under };
            let out = if over { 0.25 } else { 0.0 };
            let area = [x - out, down - out, w + 2.0 * out, h + 2.0 * out].map(|side| side * unit);
            let area = [middle + area[0], y + area[1], area[2], area[3]];
            piece(ui, skin, area, [u, v, w, h]);
        }
    }
}

/// Where the knob of the design system's switch is from its left, on or off.
fn switch(on: bool) -> Area {
    [if on { 18.0 } else { 2.0 }, 0.0, 16.0, 16.0]
}

fn draw_switch(ui: &mut Ui, right: f32, middle: f32, on: bool, knob: f32) {
    let (plate, ink) = match on {
        true => (color::accent(), color::on_accent()),
        false => (color::hover(), color::text()),
    };
    ui.rounded(right - 36.0, middle - 10.0, 36.0, 20.0, 10.0, plate);
    ui.rounded(right - 36.0 + knob, middle - 8.0, 16.0, 16.0, 8.0, ink);
}

impl Launcher {
    fn title(&self) -> String {
        match &self.page {
            Page::Home => String::new(),
            Page::Worlds(_) => lang::get("horizon.console.worlds.title"),
            Page::Servers(_) => lang::get("horizon.console.servers"),
            Page::Address(..) => lang::get("horizon.console.servers.connect"),
            Page::Shelf(..) => lang::get("horizon.console.things"),
            Page::Edit(profile) | Page::Starting(profile) => profile.name.clone(),
            Page::Store(_, _, words, _) if !words.is_empty() => words.clone(),
            Page::Store(..) => lang::get("horizon.console.get"),
            Page::Find(..) => lang::get("horizon.console.search"),
            Page::Getting(_, _, offer, _) => offer.name.clone(),
            Page::Name(None, ..) => lang::get("horizon.console.new"),
            Page::Name(Some(_), ..) => lang::get("horizon.console.rename"),
            Page::Remove(profile) => lang::tr("horizon.console.remove.title", &[&profile.name]),
            Page::Skins(..) => lang::get("horizon.console.skin"),
            Page::FindSkin(..) => lang::get("horizon.console.skin.find"),
            Page::SignIn(..) => lang::get("horizon.console.account.sign_in"),
            Page::Game(..) => lang::get("horizon.console.game"),
        }
    }

    /// The line under the title.
    pub(super) fn about(&self) -> Option<String> {
        match &self.page {
            Page::Home | Page::Edit(_) => None,
            // What the game's own list can't tell before it is too late.
            Page::Servers(profile) | Page::Address(profile, ..)
                if self.account(profile).is_none() =>
            {
                Some(lang::get("horizon.console.servers.offline"))
            }
            Page::Servers(_) | Page::Address(..) => None,
            Page::Worlds(_) => Some(lang::get("horizon.console.worlds.open")),
            Page::Shelf(_, Kind::Shaders, _) => Some(lang::get("horizon.console.shaders.one")),
            Page::Shelf(_, Kind::Mods, _) => Some(lang::get("horizon.console.mods.some")),
            Page::Shelf(..) => Some(lang::tr(
                "horizon.console.packs.copy",
                &[&profiles::packs_folder(&self.home).display()],
            )),
            Page::Store(_, _, _, None) => Some(lang::get("horizon.console.searching")),
            Page::Store(_, _, _, Some(offers)) if offers.is_empty() => {
                Some(lang::get("horizon.console.nothing"))
            }
            Page::Store(..) => Some(lang::get("horizon.console.get.on")),
            Page::Find(..) => Some(lang::get("horizon.console.search.words")),
            Page::Getting(_, _, _, bytes) => {
                let size = format!("{}.{}", bytes / 1_000_000, bytes / 100_000 % 10);
                Some(lang::tr("horizon.console.getting", &[&size]))
            }
            Page::Name(..) => Some(lang::get("horizon.console.name")),
            Page::Skins(..) if self.asking.is_some() => {
                Some(lang::get("horizon.console.searching"))
            }
            Page::Skins(..) => Some(lang::tr(
                "horizon.console.skin.about",
                &[&looks::folder(&self.home).display()],
            )),
            Page::FindSkin(..) => Some(lang::get("horizon.console.skin.player")),
            Page::Remove(_) => Some(lang::get("horizon.console.remove.kept")),
            Page::SignIn(_, Some(code)) => {
                let address = code.address.trim_start_matches("https://");
                let address = address.trim_start_matches("www.");
                Some(lang::tr("horizon.console.account.code", &[&address]))
            }
            Page::SignIn(_, None) | Page::Starting(_) => {
                Some(lang::get("horizon.console.account.connecting"))
            }
            Page::Game(_, 0) => Some(lang::get("horizon.console.game.asking")),
            Page::Game(bytes, all) if bytes == all => {
                Some(lang::get("horizon.console.game.preparing"))
            }
            Page::Game(bytes, all) => {
                let [came, all] = [bytes, all].map(|size| size / 1_000_000);
                Some(lang::tr("horizon.console.game.getting", &[&came, &all]))
            }
        }
    }

    fn hints(&self) -> Vec<(MenuJob, &'static str)> {
        let select = (MenuJob::Confirm, "horizon.console.select");
        let back = (MenuJob::Back, "horizon.console.back");
        match &self.page {
            Page::Home => vec![select],
            Page::Shelf(_, _, items) => {
                let does = match self.focus.checked_sub(1).and_then(|at| items.get(at)) {
                    Some(item) if item.on => "horizon.console.turn_off",
                    Some(_) => "horizon.console.turn_on",
                    None => "horizon.console.select",
                };
                let get = (MenuJob::Alternate, "horizon.console.get");
                vec![(MenuJob::Confirm, does), get, back]
            }
            Page::Store(_, _, _, offers) => {
                let mut hints = vec![(MenuJob::Alternate, "horizon.console.search"), back];
                if offers.as_ref().is_some_and(|offers| !offers.is_empty()) {
                    hints.insert(0, (MenuJob::Confirm, "horizon.console.download"));
                }
                hints
            }
            // The keyboard has its own.
            Page::Name(..) | Page::Address(..) | Page::Find(..) | Page::FindSkin(..) => Vec::new(),
            Page::SignIn(..) if self.refused.is_some() => {
                vec![(MenuJob::Confirm, "horizon.console.account.retry"), back]
            }
            Page::Getting(..) | Page::SignIn(..) | Page::Starting(_) | Page::Game(..) => vec![back],
            Page::Edit(_)
            | Page::Worlds(_)
            | Page::Servers(_)
            | Page::Remove(_)
            | Page::Skins(..) => vec![select, back],
        }
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        self.drawn = Instant::now();
        let mut spots = Vec::new();
        ui.rounded(0.0, 0.0, ui.w, ui.h, 0.0, color::bg());
        self.draw_behind(ui, 1.0);
        if self.page == Page::Home {
            self.draw_home(ui, &mut spots);
        } else {
            self.draw_page(ui, &mut spots);
        }
        self.draw_hints(ui, &mut spots);
        // A page fades in from under what is behind it.
        self.draw_behind(ui, self.motion.coming());
        self.spots = spots;
    }

    /// The landscape, as dark as this page's words need it.
    fn draw_behind(&self, ui: &mut Ui, whole: f32) {
        if whole <= 0.0 {
            return;
        }
        if let Some(scene) = self.gallery.get(&Art::Scene) {
            drift(ui, &scene, self.motion.time(), whole);
            if whole == 1.0 {
                petals(ui, self.motion.time());
            }
        }
        let (w, h) = (ui.w, ui.h);
        let dark = |by: f32| color::with_alpha(color::bg(), by * whole);
        if self.page != Page::Home {
            ui.rounded(0.0, 0.0, w, h, 0.0, dark(VEIL));
            return;
        }
        let [left, bottom, top] = SHADES;
        let [across, down] = &self.shades;
        for (picture, area, part, by) in [
            (across, [0.0, 0.0, w * 0.66, h], WHOLE, left),
            (down, [0.0, h * 0.38, w, h * 0.62], WHOLE, bottom),
            (down, [0.0, 0.0, w, 120.0], [0.0, 1.0, 1.0, 0.0], top),
        ] {
            ui.picture(picture, area, part, 0.0, dark(by));
        }
    }

    /// The same place at once for a player who wants menus to stand still.
    fn wobbling(&self, wobble: &Wobble, area: Area) -> Area {
        match self.pad.menu_motion {
            true => wobble.towards(area),
            false => area,
        }
    }

    /// The plate and ring of what is in focus, under its words: on its way there from the last one.
    fn highlight(&self, ui: &mut Ui, area: Area) {
        glass(
            ui,
            self.wobbling(&self.motion.focus, larger(area, GROWN)),
            true,
        );
    }

    fn draw_page(&self, ui: &mut Ui, spots: &mut Vec<(Area, Spot)>) {
        let width = ui.w - 2.0 * GUTTER;
        let title = self.title();
        let size = ui.fit(Face::SemiBold, ui_theme::sizes().display, &title, width);
        let above = TOP + RISE * self.motion.coming();
        ui.text_line(
            Face::SemiBold,
            size,
            TITLE,
            GUTTER,
            above,
            color::text(),
            &title,
        );
        // Why something wasn't done stands where the page's line does: nothing moves, nothing is covered.
        let y = above + TITLE + 4.0;
        let below = match (&self.refused, self.about()) {
            (Some(why), _) => {
                ui.rounded(GUTTER, y + 9.0, 6.0, 6.0, 3.0, color::accent());
                paragraph(ui, GUTTER + 16.0, y, width - 16.0, 3, why)
            }
            (None, Some(about)) => paragraph(ui, GUTTER, y, width, 3, &about),
            (None, None) => y,
        };
        let top = (y + 2.0 * LINE).max(below) + 12.0;
        match &self.page {
            Page::Shelf(_, kind, _) => {
                self.draw_kinds(ui, top, *kind, spots);
                self.draw_beside(ui, top + TAB + 16.0, spots);
            }
            Page::Store(_, kind, ..) => {
                self.draw_kinds(ui, top, *kind, spots);
                self.draw_beside(ui, top + TAB + 16.0, spots);
            }
            Page::Skins(_, looks) => self.draw_skins(ui, top, looks, spots),
            Page::Name(_, words, keyboard)
            | Page::Address(_, words, keyboard)
            | Page::FindSkin(_, words, keyboard)
            | Page::Find(_, _, words, keyboard) => {
                plate(ui, [GUTTER, top, width, ROW]);
                let field = [GUTTER + 16.0, top, width, ROW];
                let after = label(ui, field, ui_theme::sizes().title, color::text(), words);
                let caret = [GUTTER + 18.0 + after, top + 14.0, 2.0, ROW - 28.0];
                let [x, _, w, _] = self.motion.glide(Slot::Caret, caret);
                let seen = 0.6 + 0.4 * (self.motion.time() * 6.0).sin();
                let ink = color::with_alpha(color::accent(), seen);
                ui.rounded(x, caret[1], w, caret[3], 0.0, ink);
                let motion = self.pad.menu_motion.then_some(&self.motion.keys);
                keyboard.draw(ui, false, self.glyphs, KEYS, motion);
            }
            Page::SignIn(_, Some(code)) => draw_code(ui, code, GUTTER, top),
            Page::Game(bytes, all) => {
                let came = (width * *bytes as f32 / (*all).max(1) as f32).max(BAR);
                ui.rounded(GUTTER, top, width, BAR, BAR / 2.0, color::hover());
                let [_, _, came, _] = self.motion.glide(Slot::Bar, [GUTTER, 0.0, came, 0.0]);
                ui.rounded(GUTTER, top, came, BAR, BAR / 2.0, color::accent());
                // A light goes along it: it works, also while the number stands.
                let long = came * 0.18;
                let at = (self.motion.time() * 0.55).fract();
                let seen = 0.45 * (at * std::f32::consts::PI).sin();
                let ink = color::with_alpha(color::text(), seen);
                let x = GUTTER + (came - long) * at;
                ui.rounded(x, top, long, BAR, BAR / 2.0, ink);
            }
            Page::SignIn(..) | Page::Starting(_) | Page::Getting(..) => {}
            _ => self.draw_beside(ui, top, spots),
        }
    }

    fn draw_hints(&self, ui: &mut Ui, spots: &mut Vec<(Area, Spot)>) {
        let (mut x, y) = (GUTTER + 16.0, ui.h - 28.0 - LINE);
        let hints = self.hints();
        let size = ui_theme::sizes().ui;
        let wide: f32 = (hints.iter())
            .map(|(_, key)| HINT + 6.0 + ui.measure(Face::Regular, size, &lang::get(key)) + GAP)
            .sum();
        if wide > 0.0 {
            let ink = color::with_alpha(color::bg(), PLATE);
            ui.rounded(
                GUTTER,
                y - 6.0,
                wide + 12.0,
                LINE + 12.0,
                LINE / 2.0 + 6.0,
                ink,
            );
        }
        for (job, key) in hints {
            let from = x;
            let glyph = Glyph::menu(job, self.glyphs);
            x += ui.button_glyph(glyph, HINT, x, y + LINE / 2.0) + 6.0;
            x += ui.text_line(
                Face::Regular,
                size,
                LINE,
                x,
                y,
                color::text(),
                &lang::get(key),
            );
            spots.push((
                [from, y - 8.0, x - from, LINE + 16.0],
                Spot::Press(job.button()),
            ));
            x += GAP;
        }
    }

    /// The page's list, and beside it what is in focus.
    fn draw_beside(&self, ui: &mut Ui, top: f32, spots: &mut Vec<(Area, Spot)>) {
        let width = ui.w - 2.0 * GUTTER;
        let list = (width * LIST).round();
        self.draw_list(ui, [GUTTER, top, list, 0.0], spots);
        let x = GUTTER + list + GAP;
        self.draw_focused(ui, [x, top, ui.w - GUTTER - x, ui.h - 72.0 - top], spots);
    }

    /// The rows from `top` to the hints: the focused one stays in sight.
    fn draw_list(&self, ui: &mut Ui, [x, top, width, _]: Area, spots: &mut Vec<(Area, Spot)>) {
        let shown = (((ui.h - 72.0 - top) / ROW).floor() as usize).max(1);
        let first = (self.focus + 1).saturating_sub(shown);
        let rows = self.rows();
        let seen = rows.len().saturating_sub(first).min(shown);
        if seen > 0 {
            plate(ui, [x, top, width, seen as f32 * ROW]);
            let y = top + (self.focus - first) as f32 * ROW;
            self.highlight(ui, [x, y, width, ROW]);
        }
        for (i, row) in rows.iter().enumerate().skip(first).take(shown) {
            let area = [x, top + (i - first) as f32 * ROW, width, ROW];
            let thumb = [x + 16.0, area[1] + (ROW - THUMB) / 2.0, THUMB, THUMB];
            draw_row(ui, area, row, i == self.focus);
            if let Some(on) = row.on {
                let knob = self.motion.glide(Slot::Switch(i), switch(on));
                draw_switch(ui, x + width - 16.0, area[1] + ROW / 2.0, on, knob[0]);
            }
            let world = match &self.page {
                Page::Worlds(profile) => self.world_picture(profile, &self.worlds(profile)[i]),
                _ => None,
            };
            match world {
                Some(picture) => cover(ui, &picture, thumb, ui_theme::radius()),
                None => self.draw_art(ui, thumb, row.art.as_ref(), self.stand_in(i)),
            }
            spots.push((area, Spot::Row(i)));
        }
    }

    /// The game's picture for a row, or for what has none of its own.
    fn stand_in(&self, row: usize) -> &'static str {
        match &self.page {
            Page::Servers(_) if row == 0 => "item/name_tag",
            Page::Servers(_) => "item/ender_eye",
            Page::Shelf(..) if row == 0 => "item/emerald",
            Page::Shelf(_, kind, _) | Page::Store(_, kind, ..) => kind_art(*kind),
            Page::Edit(profile) => match self.edits(profile).get(row) {
                Some(Edit::Rename) => "item/name_tag",
                Some(Edit::SignIn | Edit::SignOut) => "item/ender_pearl",
                _ => "item/barrier",
            },
            Page::Remove(_) if row == 0 => "item/totem_of_undying",
            Page::Remove(_) => "item/barrier",
            _ => "block/grass_block_side",
        }
    }

    /// The picture, or the game's own `stand_in` until there is one.
    fn draw_art(&self, ui: &mut Ui, area: Area, art: Option<&Art>, stand_in: &'static str) {
        if let Some(picture) = art.and_then(|art| self.gallery.get(art)) {
            cover(ui, &picture, area, ui_theme::radius().min(area[2] / 6.0));
        } else if let Some(picture) = self.gallery.get(&Art::Game(stand_in)) {
            // Its edges are the picture's own.
            let [x, y, w, h] = area;
            let side = w.min(h);
            let square = [x + (w - side) / 2.0, y + (h - side) / 2.0, side, side];
            ui.picture(&picture, square, WHOLE, 0.0, CLEAR);
        }
    }

    fn world_picture(&self, profile: &Profile, world: &WorldEntry) -> Option<Arc<Picture>> {
        // The larger one, once the world was played since there is one.
        let picture = |file| self.gallery.get(&world_art(profile, world, file));
        picture(VIEW).or_else(|| picture("icon.png"))
    }

    fn worn(&self, profile: &Profile) -> Option<(Arc<Picture>, bool)> {
        let look = self.has(profile)?.look.as_ref()?;
        let skin = self.gallery.get(&Art::Skin(look.skin.clone()))?;
        Some((skin, look.slim))
    }

    /// What is in focus, larger, and what there is to say about it.
    fn draw_focused(&self, ui: &mut Ui, area: Area, spots: &mut Vec<(Area, Spot)>) {
        let [x, y, w, h] = area;
        let rows = self.rows();
        let Some(row) = rows.get(self.focus) else {
            return;
        };
        plate(ui, area);
        let inner = [x + GAP, y + GAP, w - 2.0 * GAP, h - 2.0 * GAP];
        let [x, y, w, _] = inner;
        if let Page::Store(_, _, _, Some(offers)) = &self.page {
            if let Some(offer) = offers.get(self.focus) {
                let icon = [x, y, 96.0, 96.0];
                self.draw_art(ui, icon, row.art.as_ref(), self.stand_in(self.focus));
                draw_offer(ui, offer, inner, spots);
            }
            return;
        }
        if let Page::Edit(profile) | Page::Remove(profile) = &self.page {
            if let Some((skin, slim)) = self.worn(profile) {
                let height = (h - 2.0 * GAP).min(320.0);
                let place = [x + w / 2.0, area[1] + (h - height) / 2.0, height];
                figure(ui, &skin, slim, place, self.breath());
            }
            return;
        }
        let tall = (h - 2.0 * GAP - 80.0).min(w);
        let picture = match &self.page {
            Page::Worlds(profile) => (self.worlds(profile).get(self.focus))
                .and_then(|world| self.world_picture(profile, world)),
            _ => None,
        };
        match picture {
            Some(picture) => cover(ui, &picture, [x, y, w, tall], ui_theme::radius()),
            None => {
                // Not larger than it stays sharp.
                let side = tall.min(160.0);
                let area = [x + (w - side) / 2.0, y + (tall - side) / 2.0, side, side];
                self.draw_art(ui, area, row.art.as_ref(), self.stand_in(self.focus));
            }
        }
        let y = y + tall + 12.0;
        let size = ui.fit(Face::Medium, ui_theme::sizes().title, &row.label, w);
        label(ui, [x, y, w, 36.0], size, color::text(), &row.label);
        let detail = match row.on {
            Some(true) => lang::get("horizon.console.on"),
            Some(false) => lang::get("horizon.console.off"),
            None => row.detail.clone(),
        };
        mono(ui, x, y + 36.0, LINE, &detail);
    }

    /// The skins as they look on a player, some rows of them.
    fn draw_skins(&self, ui: &mut Ui, top: f32, looks: &[Look], spots: &mut Vec<(Area, Spot)>) {
        let width = ui.w - 2.0 * GUTTER;
        let across = ((width + APART) / COLUMNS as f32).floor();
        let shown = (((ui.h - 64.0 - top) / (SKIN + APART)).floor() as usize).max(1);
        let first = (self.focus / COLUMNS + 1).saturating_sub(shown) * COLUMNS;
        let place = |i: usize| {
            let at = i - first;
            let x = GUTTER + (at % COLUMNS) as f32 * across;
            let y = top + (at / COLUMNS) as f32 * (SKIN + APART);
            [x, y, across - APART, SKIN]
        };
        self.highlight(ui, place(self.focus));
        for i in (first..=looks.len()).take(shown * COLUMNS) {
            let area = place(i);
            let [x, y, ..] = area;
            if i != self.focus {
                plate(ui, area);
            }
            let middle = x + area[2] / 2.0;
            let name = match i.checked_sub(1).map(|at| &looks[at]) {
                Some(look) => {
                    if let Some(skin) = self.gallery.get(&Art::Skin(look.skin.clone())) {
                        let breath = if i == self.focus { self.breath() } else { 0.0 };
                        figure(ui, &skin, look.slim, [middle, y + 14.0, 140.0], breath);
                    }
                    match look.slim {
                        true => lang::tr("horizon.console.skin.slim", &[&look.name]),
                        false => look.name.clone(),
                    }
                }
                None => {
                    let art = [middle - 32.0, y + 50.0, 64.0, 64.0];
                    self.draw_art(ui, art, None, "item/name_tag");
                    lang::get("horizon.console.search")
                }
            };
            let size = ui.fit(Face::Medium, ui_theme::sizes().label, &name, area[2] - 12.0);
            let left = middle - ui.measure(Face::Medium, size, &name) / 2.0;
            label(
                ui,
                [left, y + SKIN - 36.0, 0.0, LINE],
                size,
                color::text(),
                &name,
            );
            spots.push((area, Spot::Row(i)));
        }
    }

    /// One profile at a time: where it was left and the way back there, who plays, then everything it has.
    fn draw_home(&self, ui: &mut Ui, spots: &mut Vec<(Area, Spot)>) {
        let sizes = ui_theme::sizes();
        let width = ui.w - 2.0 * GUTTER;
        let mut tabs: Vec<_> = (self.profiles.iter().enumerate())
            .map(|(i, profile)| (profile.name.clone(), Spot::Place(i)))
            .collect();
        tabs.push(("+".to_owned(), Spot::Place(self.profiles.len())));
        self.draw_tabs(ui, TOP, &tabs, self.place, spots);

        let profile = self.profiles.get(self.place);
        let world = profile.and_then(|profile| self.worlds(profile).first());
        let (over, name, about) = match (profile, world) {
            (None, _) => (
                String::new(),
                lang::get("horizon.console.title"),
                lang::get("horizon.console.new.about"),
            ),
            (Some(profile), _) if self.missing.is_some() => (
                String::new(),
                profile.name.clone(),
                lang::get("horizon.console.game.none"),
            ),
            (Some(profile), None) => (
                String::new(),
                profile.name.clone(),
                lang::get("horizon.console.first"),
            ),
            (Some(_), Some(world)) => (
                lang::get("horizon.console.last"),
                world.name.clone(),
                about_world(world),
            ),
        };
        let tiles_y = ui.h - 76.0 - TILE + RISE * self.motion.coming();
        let buttons_y = tiles_y - 32.0 - LARGE;
        let room = width - FIGURE[0] - 2.0 * GAP;
        // From the buttons up, as much as there is to say.
        let words = match &self.refused {
            Some(why) => wrap(ui, Face::Regular, sizes.body, why, SAID - 16.0)
                .len()
                .min(3),
            None => wrap(ui, Face::Regular, sizes.body, &about, SAID)
                .len()
                .min(3),
        };
        let y = buttons_y - 20.0 - words as f32 * LINE;
        match &self.refused {
            Some(why) => {
                ui.rounded(GUTTER, y + 9.0, 6.0, 6.0, 3.0, color::accent());
                paragraph(ui, GUTTER + 16.0, y, SAID - 16.0, 3, why)
            }
            None => paragraph(ui, GUTTER, y, SAID, 3, &about),
        };
        let size = ui.fit(Face::SemiBold, HERO, &name, room);
        let y = y - 80.0;
        ui.text_line(
            Face::SemiBold,
            size,
            76.0,
            GUTTER - 2.0,
            y,
            color::text(),
            &name,
        );
        ui.text_line(
            Face::Medium,
            sizes.body,
            LINE,
            GUTTER,
            y - LINE,
            color::accent(),
            &over,
        );

        let goes = self.goes();
        let tiles = goes.iter().filter(|go| go.is_tile()).count().max(1) as f32;
        let tile = ((width - (tiles - 1.0) * APART) / tiles).floor();
        let (mut button_x, mut tile_x) = (GUTTER, GUTTER);
        let mut placed = Vec::new();
        for go in goes {
            let text = lang::get(self.go_label(go));
            let area = match go {
                Go::Skin => {
                    let [w, h] = FIGURE;
                    [GUTTER + width - w, tiles_y - 32.0 - h, w, h]
                }
                go if go.is_tile() => {
                    tile_x += tile + APART;
                    [tile_x - tile - APART, tiles_y, tile, TILE]
                }
                _ => {
                    let w = (ui.measure(Face::Medium, 18.0, &text) + 56.0).round();
                    button_x += w + 12.0;
                    [button_x - w - 12.0, buttons_y, w, LARGE]
                }
            };
            placed.push((go, text, area));
        }
        // The one accent on this page is where the player is.
        let large = |go: Go| go != Go::Skin && !go.is_tile();
        if let Some((go, _, area)) = placed.get(self.focus) {
            if large(*go) {
                let area = larger(*area, GROWN / 2.0);
                let [x, y, w, h] = self.wobbling(&self.motion.button, area);
                ui.rounded(x, y, w, h, h / 2.0, color::accent());
            } else {
                self.highlight(ui, *area);
            }
        }
        for (i, (go, text, area)) in placed.into_iter().enumerate() {
            let focused = i == self.focus;
            spots.push((area, Spot::Go(i)));
            if large(go) {
                let [x, y, w, h] = area;
                let ink = if focused {
                    color::on_accent()
                } else {
                    let dark = color::with_alpha(color::bg(), PLATE);
                    ui.rounded(x, y, w, h, h / 2.0, dark);
                    ui.rounded(x, y, w, h, h / 2.0, color::hover());
                    color::text()
                };
                label(ui, [x + 28.0, y, w, h], 18.0, ink, &text);
                continue;
            }
            if !focused {
                plate(ui, area);
            }
            match profile {
                Some(profile) if go == Go::Skin => self.draw_player(ui, area, profile, &text),
                Some(profile) => self.draw_tile(ui, area, (i, go), profile, &text),
                None => {}
            }
        }
    }

    /// Up and down as the player's chest.
    fn breath(&self) -> f32 {
        0.5 + 0.5 * (self.motion.time() * 2.2).sin()
    }

    /// Who plays, as they look.
    fn draw_player(&self, ui: &mut Ui, area: Area, profile: &Profile, text: &str) {
        let [x, y, w, h] = area;
        if let Some((skin, slim)) = self.worn(profile) {
            let place = [x + w / 2.0, y + 24.0, h - 88.0];
            figure(ui, &skin, slim, place, self.breath());
        }
        let size = ui.fit(Face::Medium, ui_theme::sizes().body, text, w - 24.0);
        let left = x + (w - ui.measure(Face::Medium, size, text)) / 2.0;
        label(ui, [left, y + h - 50.0, w, 36.0], size, color::text(), text);
    }

    fn draw_tile(
        &self,
        ui: &mut Ui,
        area: Area,
        (i, go): (usize, Go),
        profile: &Profile,
        text: &str,
    ) {
        let [x, y, w, h] = area;
        // From its tile, which rises with the page.
        let icon = [EDGE, EDGE, ICON, ICON];
        let icon = larger(icon, if i == self.focus { GROWN } else { 0.0 });
        let [left, top, side, _] = self.motion.glide(Slot::Icon(i), icon);
        let icon = [x + left, y + top, side, side];
        match go {
            Go::Worlds => {
                let world = self.worlds(profile).first();
                match world.and_then(|world| self.world_picture(profile, world)) {
                    // As wide as the words below it.
                    Some(picture) => {
                        let wide = [x + EDGE, y + EDGE, w - 2.0 * EDGE, ICON];
                        cover(ui, &picture, wide, ui_theme::radius());
                    }
                    None => self.draw_art(ui, icon, None, "block/grass_block_side"),
                }
            }
            Go::Servers => {
                let own = (self.servers(profile).iter()).find_map(|server| server.icon.clone());
                self.draw_art(ui, icon, own.map(Art::Encoded).as_ref(), "item/ender_eye");
            }
            Go::Shelf(kind) => {
                let own = (self.has(profile)).and_then(|has| has.things[kind as usize].1.as_ref());
                self.draw_art(ui, icon, own, kind_art(kind));
            }
            _ => {
                if let Some((skin, _)) = self.worn(profile) {
                    face(ui, &skin, icon[0], icon[1], side);
                }
            }
        }
        let room = w - 2.0 * EDGE;
        let size = ui.fit(Face::Medium, ui_theme::sizes().body, text, room);
        let below = y + h - 56.0;
        label(ui, [x + EDGE, below, room, 26.0], size, color::text(), text);
        let detail = self.go_detail(go, profile);
        let size = ui.fit(Face::Mono, ui_theme::sizes().caption, &detail, room);
        ui.text_line(
            Face::Mono,
            size,
            20.0,
            x + EDGE,
            below + 26.0,
            color::muted(),
            &detail,
        );
    }

    fn go_label(&self, go: Go) -> &'static str {
        match go {
            Go::Game => "horizon.console.game",
            Go::Continue => "horizon.console.continue",
            // Beside Continue it says where else it leads.
            Go::Play if self.goes()[0] == Go::Continue => "horizon.console.menu",
            Go::Play => "horizon.console.play",
            Go::Worlds => "horizon.console.worlds.title",
            Go::Servers => "horizon.console.servers",
            Go::Shelf(kind) => kind.title(),
            Go::Skin => "horizon.console.skin",
            Go::Edit => "horizon.console.profile",
            Go::New => "horizon.console.new",
            Go::SignIn => "horizon.console.account.sign_in",
        }
    }

    fn go_detail(&self, go: Go, profile: &Profile) -> String {
        match go {
            Go::Worlds => self.worlds(profile).len().to_string(),
            Go::Servers => match self.servers(profile).len() {
                0 => lang::get("horizon.console.servers.connect"),
                some => some.to_string(),
            },
            Go::Shelf(kind) => match self.has[self.place].things[kind as usize].0 {
                0 => lang::get("horizon.console.off"),
                on => lang::tr("horizon.console.count_on", &[&on]),
            },
            Go::Edit if self.account(profile).is_some() => lang::get("horizon.console.account"),
            Go::Edit => profile.name.clone(),
            _ => String::new(),
        }
    }

    fn draw_kinds(&self, ui: &mut Ui, y: f32, current: Kind, spots: &mut Vec<(Area, Spot)>) {
        let tabs = Kind::ALL.map(|kind| (lang::get(kind.title()), Spot::Tab(kind)));
        self.draw_tabs(ui, y, &tabs, current as usize, spots);
    }

    /// Tabs between the buttons that go from one to the next. The current one stays in sight.
    fn draw_tabs(
        &self,
        ui: &mut Ui,
        y: f32,
        tabs: &[(String, Spot)],
        current: usize,
        spots: &mut Vec<(Area, Spot)>,
    ) {
        let size = ui_theme::sizes().body;
        let widths: Vec<f32> = (tabs.iter())
            .map(|(text, spot)| {
                let face = if self.face_of(*spot).is_some() {
                    FACE + 10.0
                } else {
                    0.0
                };
                (ui.measure(Face::Medium, size, text) + 36.0 + face).round()
            })
            .collect();
        let bumper = |ui: &mut Ui, job, x| {
            ui.button_glyph(Glyph::menu(job, self.glyphs), HINT, x, y + TAB / 2.0)
        };
        let mut x = GUTTER + bumper(ui, MenuJob::PagePrev, GUTTER) + 12.0;
        let room = ui.w - GUTTER - 60.0 - x;
        let all: f32 = widths.iter().sum();
        let ink = color::with_alpha(color::bg(), PLATE);
        ui.rounded(x, y, all.min(room), TAB, TAB / 2.0, ink);
        let mut first = 0;
        while first < current && widths[first..=current].iter().sum::<f32>() > room {
            first += 1;
        }
        let end = x + room;
        let before: f32 = widths[first..current].iter().sum();
        let pill = [x + before, y, widths[current], TAB];
        let pill = self.wobbling(&self.motion.tab, pill);
        ui.rounded(pill[0], y, pill[2], TAB, TAB / 2.0, color::text());
        for (i, ((text, spot), w)) in tabs.iter().zip(widths).enumerate().skip(first) {
            if x + w > end && i > current {
                break;
            }
            let ink = if i == current {
                color::bg()
            } else {
                color::text()
            };
            let mut left = x + 18.0;
            if let Some(skin) = self.face_of(*spot) {
                face(ui, &skin, left, y + (TAB - FACE) / 2.0, FACE);
                left += FACE + 10.0;
            }
            label(ui, [left, y, w, TAB], size, ink, text);
            spots.push(([x, y, w, TAB], *spot));
            x += w;
        }
        bumper(ui, MenuJob::PageNext, x + 12.0);
    }

    /// The face on a profile's tab.
    fn face_of(&self, spot: Spot) -> Option<Arc<Picture>> {
        match spot {
            Spot::Place(at) => Some(self.worn(self.profiles.get(at)?)?.0),
            _ => None,
        }
    }

    /// The pointer's button, at `ui.cursor`. The profile to play, once one is chosen.
    pub fn click(&mut self, ui: &Ui) -> Option<Profile> {
        let (cx, cy) = ui.cursor;
        let under = |[x, y, w, h]: Area| cx >= x && cx < x + w && cy >= y && cy < y + h;
        let (_, spot) = *self.spots.iter().find(|(area, _)| under(*area))?;
        match spot {
            Spot::Press(button) => return self.button(button),
            Spot::Tab(kind) => self.show_kind(kind),
            Spot::Place(place) => self.show_place(place),
            Spot::Go(at) | Spot::Row(at) => {
                self.focus = at;
                return self.confirm();
            }
        }
        None
    }
}

fn kind_art(kind: Kind) -> &'static str {
    match kind {
        Kind::Packs => "item/painting",
        Kind::Shaders => "item/glowstone_dust",
        Kind::Mods => "block/crafting_table_front",
    }
}

/// The design system's list: a picture, the name, a detail or a switch on the right, a rule below.
fn draw_row(ui: &mut Ui, area: Area, row: &Row, focused: bool) {
    let [x, y, width, height] = area;
    let sizes = ui_theme::sizes();
    if !focused {
        ui.rounded(x, y + height - 1.0, width, 1.0, 0.0, color::border());
    }
    let left = x + INDENT;
    let mut right = x + width - 16.0;
    if row.on.is_some() {
        right -= 52.0;
    }
    if !row.detail.is_empty() {
        // A long one gives way to the name.
        let room = (right - left) * 0.6;
        let size = ui.fit(Face::Mono, sizes.caption, &row.detail, room);
        right -= ui.measure(Face::Mono, size, &row.detail);
        let ink = color::muted();
        ui.text_line(Face::Mono, size, height, right, y, ink, &row.detail);
        right -= 16.0;
    }
    let size = ui.fit(Face::Medium, sizes.body, &row.label, right - left);
    label(
        ui,
        [left, y, width, height],
        size,
        color::text(),
        &row.label,
    );
}

/// Beside its icon the name, below them what it is.
fn draw_offer(ui: &mut Ui, offer: &Offer, [x, y, width, _]: Area, spots: &mut Vec<(Area, Spot)>) {
    let sizes = ui_theme::sizes();
    let beside = x + 96.0 + 20.0;
    let room = width - 96.0 - 20.0;
    let size = ui.fit(Face::Medium, sizes.title, &offer.name, room);
    label(
        ui,
        [beside, y + 14.0, room, 40.0],
        size,
        color::text(),
        &offer.name,
    );
    let count = lang::tr("horizon.console.downloads", &[&short(offer.downloads)]);
    mono(ui, beside, y + 54.0, LINE, &count);
    let summary = offer.summary.replace('\n', " ");
    let y = paragraph(ui, x, y + 96.0 + 20.0, width, 7, &summary) + 16.0;
    if offer.installed {
        mono(ui, x, y, PILL, &lang::get("horizon.console.installed"));
        return;
    }
    let text = lang::get("horizon.console.download");
    let w = (ui.measure(Face::Medium, sizes.body, &text) + 40.0).round();
    ui.rounded(x, y, w, PILL, PILL / 2.0, color::accent());
    let area = [x + 20.0, y, w, PILL];
    label(ui, area, sizes.body, color::on_accent(), &text);
    spots.push(([x, y, w, PILL], Spot::Press(MenuJob::Confirm.button())));
}

/// The code to type, beside the page's address for a phone's camera. The address goes without the code:
/// Microsoft's page answers any `?otc=` with an error.
fn draw_code(ui: &mut Ui, code: &Code, x: f32, y: f32) {
    let sizes = ui_theme::sizes();
    let mut left = x;
    if let Some(modules) = qr::encode(&code.address) {
        let module = QR / (qr::SIZE + 8) as f32;
        ui.rounded(x, y, QR, QR, ui_theme::radius(), 0xffff_ffff);
        for (i, row) in modules.iter().enumerate() {
            let top = y + (i + 4) as f32 * module;
            let mut at = 0;
            // Dark modules side by side are one piece, without seams.
            for run in row.chunk_by(|a, b| a == b) {
                if run[0] {
                    let from = x + (at + 4) as f32 * module;
                    let width = run.len() as f32 * module;
                    ui.rounded(from, top, width, module, 0.0, 0xff10_1010);
                }
                at += run.len();
            }
        }
        left += QR + 2.0 * GAP;
    }
    let top = y + (QR - CODE - 12.0 - LINE) / 2.0;
    ui.text_line(Face::Mono, CODE, CODE, left, top, color::text(), &code.user);
    let waiting = lang::get("horizon.console.account.waiting");
    let below = top + CODE + 12.0;
    ui.text_line(
        Face::Regular,
        sizes.body,
        LINE,
        left,
        below,
        color::muted(),
        &waiting,
    );
}
