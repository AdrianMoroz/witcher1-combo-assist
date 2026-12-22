//! All timing thresholds and compatibility-sensitive capture constants.
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const CAPTURE_SIZE: usize = 80;
pub const RGB_CHANNELS: usize = 3;
pub const RGB_LEN: usize = CAPTURE_SIZE * CAPTURE_SIZE * RGB_CHANNELS;
pub const BGRA_CHANNELS: usize = 4;
pub const DRAW_OFFSET: i32 = 4;
pub const BACKGROUND_GRAY: u8 = 96;
pub const BACKGROUND_ALPHA: u8 = 255;
pub const ANIMATION_FRAME: u32 = 0;
pub const POLL_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);
pub const INITIAL_RELEASE_TIMEOUT: Duration = Duration::from_secs(3);
pub const INACTIVITY_TIMEOUT: Duration = Duration::from_secs(5);
pub const MAX_CHAIN_DURATION: Duration = Duration::from_secs(45);
pub const MAX_AUTOMATIC_CLICKS: u8 = 8;
pub const CLEAR_FRAMES_REQUIRED: u8 = 2;
pub const MATCH_FRAMES_REQUIRED: u8 = 2;
pub const MIN_CLICK_INTERVAL: Duration = Duration::from_millis(240);
pub const RECORD_DURATION: Duration = Duration::from_secs(6);
pub const MAX_CLIP_FRAMES: usize = 400;
pub const MAX_STORED_FRAMES: usize = 3600;
pub const MIN_FLAME_SAMPLES: usize = 3;
pub const MIN_OTHER_SAMPLES: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub toggle_key: u8,
    pub exit_key: u8,
    pub movement_pixels: f64,
    pub sounds: bool,
    pub use_default_profile: bool,
    pub overlay: bool,
    pub corner: Corner,
    pub large_overlay: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            toggle_key: 8,
            exit_key: 12,
            movement_pixels: 200.0,
            sounds: true,
            use_default_profile: false,
            overlay: true,
            corner: Corner::TopLeft,
            large_overlay: false,
        }
    }
}

impl Preferences {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=12).contains(&self.toggle_key) || !(1..=12).contains(&self.exit_key)
            || self.toggle_key == self.exit_key
        {
            return Err("Choose distinct function keys (F1 through F12).".into());
        }
        if !self.movement_pixels.is_finite() || self.movement_pixels <= 0.0 {
            return Err("Movement allowance must be a positive finite number.".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayPlacement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub font_height: i32,
}

pub fn overlay_placement(client: ClientRect, corner: Corner, large: bool) -> Option<OverlayPlacement> {
    const MARGIN: i32 = 14;
    let (width, height, font_height) = if large { (440, 58, 27) } else { (330, 42, 20) };
    if client.width < width + MARGIN * 2 || client.height < height + MARGIN * 2 {
        return None;
    }
    let x = match corner {
        Corner::TopLeft | Corner::BottomLeft => client.x + MARGIN,
        Corner::TopRight | Corner::BottomRight => client.x + client.width - width - MARGIN,
    };
    let y = match corner {
        Corner::TopLeft | Corner::TopRight => client.y + MARGIN,
        Corner::BottomLeft | Corner::BottomRight => client.y + client.height - height - MARGIN,
    };
    Some(OverlayPlacement { x, y, width, height, font_height })
}
