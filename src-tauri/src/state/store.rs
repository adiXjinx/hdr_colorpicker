use parking_lot::RwLock;

use crate::capture::FrozenFrame;

use super::types::{CalibrationSettings, SamplePayload};

#[derive(Default)]
pub struct AppState {
    pub frozen_frame: RwLock<Option<FrozenFrame>>,
    pub calibration: RwLock<CalibrationSettings>,
    pub last_sample: RwLock<Option<SamplePayload>>,
    pub frontend_ready: RwLock<bool>,
}
