//! The mouse pointer on a PlayStation 5 (docs/ps5.md): the console draws none.
#![cfg(target_vendor = "ps5")]
use horizon_client::hud::{HudAtlas, HudBatch, rgba};
use winit::{platform::ps5::WindowExtPs5, window::Window};

/// The arrow's corners from its tip, in GUI pixels, as triangles: the head, then the tail.
const ARROW: [[[f32; 2]; 3]; 4] = [
    [[0.0, 0.0], [0.0, 11.0], [4.0, 7.5]],
    [[0.0, 0.0], [4.0, 7.5], [8.0, 7.5]],
    [[2.4, 8.0], [4.4, 12.6], [6.2, 11.8]],
    [[2.4, 8.0], [6.2, 11.8], [4.2, 7.2]],
];

/// Draws it over everything in `batch`, while it shows.
pub(super) fn draw(window: Option<&Window>, batch: &mut HudBatch, atlas: &HudAtlas) {
    let Some((window, at)) = window.and_then(|w| Some((w, w.shown_pointer()?))) else {
        return;
    };
    let size = window.inner_size();
    let tip = [
        at.x as f32 / size.width as f32 * batch.width,
        at.y as f32 / size.height as f32 * batch.height,
    ];
    let mut arrow = |[dx, dy]: [f32; 2], colour| {
        for corners in ARROW {
            let corners = corners.map(|[x, y]| [tip[0] + x + dx, tip[1] + y + dy]);
            batch.fill_triangle(atlas, corners, colour);
        }
    };
    for x in [-0.6, 0.0, 0.6] {
        for y in [-0.6, 0.0, 0.6] {
            arrow([x, y], rgba(0, 0, 0, 255));
        }
    }
    arrow([0.0, 0.0], rgba(255, 255, 255, 255));
}
