//! Splitscreen's pad router without gilrs: no player gets a pad of their own.
use super::Pads;
use horizon_client::gamepad::PadState;

pub(in crate::game) type PadId = usize;
#[derive(Default)]
pub(in crate::game) struct PadRouter {}
impl PadRouter {
    pub(in crate::game) fn adopt(&mut self, _: &mut Pads) -> Option<PadId> {
        None
    }
    pub(in crate::game) fn hand_back(&mut self, _: &mut Pads, _: Option<PadId>) {}
    pub(in crate::game) fn events(&mut self) -> Vec<super::PadEvent> {
        Vec::new()
    }
    pub(in crate::game) fn device(
        &self,
        _: PadId,
    ) -> Option<horizon_client::controller_ui::Device> {
        None
    }
    pub(in crate::game) fn lend_output(&mut self, _: &mut Pads, _: PadId) {}
    pub(in crate::game) fn reclaim_output(&mut self, _: &mut Pads) {}
    pub(in crate::game) fn play_rumbles(&mut self, _: &mut Pads, _: Option<PadId>, _: bool) {}
    pub(in crate::game) fn play_light(&mut self, _: &mut Pads, _: Option<PadId>) {}
    pub(in crate::game) fn report_status(&self, _: &mut Pads, _: Option<PadId>) {}
    pub(in crate::game) fn uuid(&self, _: PadId) -> [u8; 16] {
        [0; 16]
    }
    pub(in crate::game) fn state(&self, _: PadId) -> PadState {
        PadState::default()
    }
    pub(in crate::game) fn peaks(&self, _: PadId) -> [[f32; 2]; 2] {
        [[0.0; 2]; 2]
    }
    pub(in crate::game) fn seen(&self, _: PadId) -> horizon_client::gamepad::Seen {
        Default::default()
    }
    pub(in crate::game) fn close_output(&mut self) {}
    pub(in crate::game) fn name(&self, _: PadId) -> String {
        String::new()
    }
    pub(in crate::game) fn style(&self, _: PadId) -> horizon_client::gamepad::GlyphStyle {
        horizon_client::gamepad::GlyphStyle::Auto
    }
}
