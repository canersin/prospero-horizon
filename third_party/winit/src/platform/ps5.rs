//! # PlayStation 5
//!
//! The console draws no mouse pointer, so a title draws its own.
use crate::dpi::PhysicalPosition;
use crate::window::Window;

pub trait WindowExtPs5 {
    /// Where the pointer is. `None` while it is hidden or locked, or no mouse has moved it.
    fn shown_pointer(&self) -> Option<PhysicalPosition<f64>>;
}

impl WindowExtPs5 for Window {
    fn shown_pointer(&self) -> Option<PhysicalPosition<f64>> {
        self.window.shown_pointer()
    }
}
