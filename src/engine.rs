//! Pure state machine ported from the Python implementation.
//! Neither cursor detection nor this controller can create input by itself.
use crate::settings::*;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub window: usize,
    pub process_id: u32,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Disabled,
    Ready,
    Pressed,
    Monitoring,
    Paused,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::Ready => "Ready",
            Self::Pressed => "Attack pressed",
            Self::Monitoring => "Monitoring",
            Self::Paused => "Paused",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Controls {
    pub target: Option<Target>,
    pub toggle: bool,
    pub mouse: bool,
    pub cancel: bool,
}

#[derive(Debug, Default)]
pub struct CueGate {
    clear_frames: u8,
    match_frames: u8,
    ready: bool,
    last_event: Option<Duration>,
}

impl CueGate {
    pub fn update(&mut self, flame: bool, now: Duration) -> bool {
        if !flame {
            self.match_frames = 0;
            self.clear_frames = self.clear_frames.saturating_add(1);
            if self.clear_frames >= CLEAR_FRAMES_REQUIRED {
                self.ready = true;
            }
            return false;
        }
        self.clear_frames = 0;
        self.match_frames = self.match_frames.saturating_add(1);
        if !self.ready || self.match_frames < MATCH_FRAMES_REQUIRED {
            return false;
        }
        self.ready = false;
        if self.last_event.is_some_and(|last| now.saturating_sub(last) < MIN_CLICK_INTERVAL) {
            return false;
        }
        self.last_event = Some(now);
        true
    }
}

#[derive(Debug)]
pub struct Controller {
    pub enabled: bool,
    pub phase: Phase,
    pub clicks: u8,
    movement_pixels: f64,
    prior_toggle: bool,
    prior_mouse: bool,
    anchor: Option<Target>,
    started_at: Duration,
    last_activity: Duration,
    gate: CueGate,
}

impl Controller {
    pub fn new(prefs: &Preferences, toggle_held: bool, mouse_held: bool) -> Self {
        Self {
            enabled: false,
            phase: Phase::Disabled,
            clicks: 0,
            movement_pixels: prefs.movement_pixels,
            prior_toggle: toggle_held,
            prior_mouse: mouse_held,
            anchor: None,
            started_at: Duration::ZERO,
            last_activity: Duration::ZERO,
            gate: CueGate::default(),
        }
    }

    fn begin_chain(&mut self, target: Target, now: Duration) {
        self.anchor = Some(target);
        self.started_at = now;
        self.phase = Phase::Pressed;
        self.clicks = 0;
    }

    pub fn end_chain(&mut self, why: &str, log: &mut Vec<String>) {
        if matches!(self.phase, Phase::Pressed | Phase::Monitoring) {
            log.push(format!("Chain ended: {why}. Assist stays ON; click next enemy."));
        }
        self.anchor = None;
        self.clicks = 0;
        self.phase = if self.enabled { Phase::Ready } else { Phase::Disabled };
    }

    fn moved_too_far(&self, target: Target) -> bool {
        self.anchor.is_some_and(|anchor| {
            let dx = f64::from(target.x) - f64::from(anchor.x);
            let dy = f64::from(target.y) - f64::from(anchor.y);
            dx.hypot(dy) > self.movement_pixels
        })
    }

    /// True means the caller may sample a cursor this poll, not that it may click.
    pub fn tick(&mut self, input: Controls, now: Duration, log: &mut Vec<String>) -> bool {
        let toggle_edge = input.toggle && !self.prior_toggle;
        let mouse_edge = input.mouse && !self.prior_mouse;
        self.prior_toggle = input.toggle;
        self.prior_mouse = input.mouse;
        if toggle_edge {
            if self.enabled {
                self.enabled = false;
                self.phase = Phase::Disabled;
                self.anchor = None;
                self.clicks = 0;
                log.push("Assist OFF.".into());
            } else if input.target.is_some() {
                self.enabled = true;
                self.phase = Phase::Ready;
                log.push("Assist ON. Click an enemy normally.".into());
            } else {
                log.push("Focus the game and move the cursor inside it before enabling.".into());
            }
            return false;
        }
        if !self.enabled {
            return false;
        }
        let Some(target) = input.target else {
            if self.phase != Phase::Paused {
                self.end_chain("game lost focus or pointer left game", log);
                self.phase = Phase::Paused;
                log.push("Assist paused. Return to game and click an enemy.".into());
            }
            return false;
        };
        if self.phase == Phase::Paused {
            self.phase = Phase::Ready;
            log.push("Game restored. Waiting for a fresh manual click.".into());
            return false;
        }
        if self.anchor.is_some_and(|anchor| anchor.window != target.window || anchor.process_id != target.process_id) {
            self.end_chain("game window changed", log);
            return false;
        }
        if input.cancel {
            self.end_chain("manual control / cancel key", log);
            return false;
        }
        let elapsed = now.saturating_sub(self.started_at);
        match self.phase {
            Phase::Ready => {
                if mouse_edge {
                    self.begin_chain(target, now);
                }
            }
            Phase::Pressed => {
                if self.moved_too_far(target) || elapsed > INITIAL_RELEASE_TIMEOUT {
                    self.end_chain("initial press moved or held too long", log);
                } else if !input.mouse {
                    self.phase = Phase::Monitoring;
                    self.started_at = now;
                    self.last_activity = now;
                    self.gate = CueGate::default();
                    self.clicks = 0;
                    log.push("Monitoring new attack.".into());
                }
            }
            Phase::Monitoring => {
                if input.mouse {
                    self.end_chain("manual click", log);
                    if mouse_edge {
                        self.begin_chain(target, now);
                    }
                } else if self.moved_too_far(target) {
                    self.end_chain("cursor moved away", log);
                } else if now.saturating_sub(self.last_activity) > INACTIVITY_TIMEOUT
                    || elapsed > MAX_CHAIN_DURATION || self.clicks >= MAX_AUTOMATIC_CLICKS
                {
                    self.end_chain("chain limit or no recent cue", log);
                } else {
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    pub fn observe(&mut self, flame: bool, now: Duration) -> bool {
        self.enabled && self.phase == Phase::Monitoring && self.gate.update(flame, now)
    }

    pub fn registered_click(&mut self, now: Duration, live: bool, log: &mut Vec<String>) {
        self.clicks += 1;
        self.last_activity = now;
        let verb = if live { "Clicked" } else { "Would click" };
        log.push(format!("{verb} #{} (exact cursor-image match)", self.clicks));
    }

    pub fn status(&self, live: bool) -> String {
        format!("{} {} | {}", if live { "ASSIST" } else { "DRY RUN" },
            if self.enabled { "ON" } else { "OFF" }, self.phase.label())
    }
}

/// A portable decision boundary. Dry run never invokes the input closure.
pub fn submit_cue(
    controller: &mut Controller,
    flame: bool,
    now: Duration,
    live: bool,
    click: impl FnOnce() -> bool,
    log: &mut Vec<String>,
) {
    if controller.observe(flame, now) {
        if !live || click() {
            controller.registered_click(now, live, log);
        } else {
            controller.end_chain("input rejected or target changed", log);
        }
    }
}
