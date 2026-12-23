use std::{cell::Cell, time::Duration};
use witcher1_combo_assist::{
    calibration::{Calibration, Frame, Label},
    engine::{submit_cue, Controller, Controls, CueGate, Phase, Target},
    profile::{fingerprint, Profile},
    settings::*,
};

fn ms(value: u64) -> Duration { Duration::from_millis(value) }
const TARGET: Target = Target { window: 123, process_id: 456, x: 100, y: 200 };

fn controls(target: Option<Target>, toggle: bool, mouse: bool, cancel: bool) -> Controls {
    Controls { target, toggle, mouse, cancel }
}

struct Harness {
    controller: Controller,
    log: Vec<String>,
    now: u64,
}

impl Harness {
    fn new() -> Self {
        Self { controller: Controller::new(&Preferences::default(), false, false), log: Vec::new(), now: 0 }
    }
    fn step(&mut self, input: Controls) -> bool {
        self.now += 16;
        self.controller.tick(input, ms(self.now), &mut self.log)
    }
    fn normal(&mut self, toggle: bool, mouse: bool) -> bool {
        self.step(controls(Some(TARGET), toggle, mouse, false))
    }
    fn arm(&mut self) {
        assert!(!self.normal(true, false));
        assert!(self.controller.enabled);
        self.normal(false, false);
    }
    fn manual_attack(&mut self) {
        assert!(!self.normal(false, true));
        assert_eq!(self.controller.phase, Phase::Pressed);
        assert!(!self.normal(false, false));
        assert_eq!(self.controller.phase, Phase::Monitoring);
    }
    fn cue(&mut self, live: bool, simulated_click: &Cell<u32>) {
        for flame in [false, false, true, true, true] {
            assert!(self.normal(false, false));
            submit_cue(&mut self.controller, flame, ms(self.now), live, || {
                simulated_click.set(simulated_click.get() + 1);
                true
            }, &mut self.log);
        }
    }
}

#[test]
fn sha256_matches_python_rgb_bytes() {
    // Produced independently with Python hashlib, not game artwork.
    let mut image = vec![BACKGROUND_GRAY; RGB_LEN];
    image[..3].copy_from_slice(&[250, 130, 12]);
    assert_eq!(fingerprint(&image).unwrap(), "d96e93ec0072e9e034db520d8eed0a858627233cc45aabfc5e51a3514d85b622");
    assert!(fingerprint(&image[..10]).is_err());
}

#[test]
fn bundled_profile_is_compatible_and_rejects_unknown_image() {
    let profile = Profile::bundled().unwrap();
    assert_eq!(profile.counts(), (1, 2));
    assert!(!profile.matches(&vec![0; RGB_LEN]));
    let json = profile.to_json().unwrap();
    assert_eq!(Profile::from_json(&json).unwrap(), profile);
    assert!(Profile::from_json(&json.replace("\"size\": 80", "\"size\": 81")).is_err());
    assert!(Profile::from_json("not JSON").is_err());
}

#[test]
fn held_flame_fires_only_once_and_requires_clear_frames() {
    let mut gate = CueGate::default();
    for time in 0..10 { assert!(!gate.update(true, ms(time * 16))); }
    assert!(!gate.update(false, ms(200)));
    assert!(!gate.update(false, ms(216)));
    assert!(!gate.update(true, ms(232)));
    assert!(gate.update(true, ms(248)));
    for time in 0..60 { assert!(!gate.update(true, ms(264 + time * 16))); }
    assert!(!gate.update(false, ms(1300)));
    assert!(!gate.update(false, ms(1316)));
    assert!(!gate.update(true, ms(1332)));
    assert!(gate.update(true, ms(1348)));
}

#[test]
fn cooldown_and_noise_are_rejected() {
    let mut g = CueGate::default();
    for (flame, t, expected) in [(false,0,false),(false,16,false),(true,32,false),
        (false,48,false),(false,64,false),(true,80,false),(true,96,true),
        (false,112,false),(false,128,false),(true,144,false),(true,160,false)] {
        assert_eq!(g.update(flame, ms(t)), expected);
    }
}

#[test]
fn dry_run_never_executes_input_closure() {
    let clicks = Cell::new(0);
    let mut h = Harness::new();
    h.arm(); h.manual_attack(); h.cue(false, &clicks);
    assert_eq!(clicks.get(), 0);
    assert_eq!(h.controller.clicks, 1);
    assert!(h.log.iter().any(|entry| entry.contains("Would click #1")));
}

#[test]
fn live_one_click_per_cue_and_persistent_multi_enemy() {
    let clicks = Cell::new(0);
    let mut h = Harness::new();
    h.arm(); h.manual_attack(); h.cue(true, &clicks);
    h.now += 300;
    h.cue(true, &clicks);
    assert_eq!(clicks.get(), 2);
    h.manual_attack(); h.cue(true, &clicks);
    assert_eq!(clicks.get(), 3);
    assert!(h.controller.enabled);
}

#[test]
fn no_manual_attack_no_monitoring() {
    let mut h = Harness::new();
    h.arm();
    for _ in 0..100 { assert!(!h.normal(false, false)); }
    assert_eq!(h.controller.phase, Phase::Ready);
}

#[test]
fn enabled_waits_across_inactivity_and_movement() {
    let mut h = Harness::new();
    h.arm();
    h.now += 200_000;
    h.normal(false, false);
    assert!(h.controller.enabled);
    h.manual_attack();
    let far = Target { x: 301, ..TARGET };
    assert!(!h.step(controls(Some(far), false, false, false)));
    assert_eq!(h.controller.phase, Phase::Ready);
    h.manual_attack();
    h.now += 6000;
    assert!(!h.normal(false, false));
    assert!(h.controller.enabled);
    h.manual_attack();
}

#[test]
fn lost_focus_refocus_click_requires_new_press() {
    let mut h = Harness::new();
    h.arm(); h.manual_attack();
    assert!(!h.step(controls(None, false, false, false)));
    assert_eq!(h.controller.phase, Phase::Paused);
    assert!(!h.normal(false, true));
    assert_eq!(h.controller.phase, Phase::Ready);
    assert!(!h.normal(false, true));
    assert!(!h.normal(false, false));
    h.manual_attack();
}

#[test]
fn cancellation_and_toggle_off_outside_game() {
    let mut h = Harness::new();
    h.arm(); h.manual_attack();
    assert!(!h.step(controls(Some(TARGET), false, false, true)));
    assert_eq!(h.controller.phase, Phase::Ready);
    h.step(controls(None, true, false, false));
    assert!(!h.controller.enabled);
    assert_eq!(h.controller.phase, Phase::Disabled);
    h.step(controls(None, false, false, false));
    h.step(controls(None, true, false, false));
    assert!(!h.controller.enabled);
}

#[test]
fn click_rejection_ends_only_current_chain() {
    let mut h = Harness::new();
    h.arm(); h.manual_attack();
    for flame in [false, false, true, true] {
        assert!(h.normal(false,false));
        submit_cue(&mut h.controller, flame, ms(h.now), true, || false, &mut h.log);
    }
    assert_eq!(h.controller.phase, Phase::Ready);
    assert!(h.controller.enabled);
    assert_eq!(h.controller.clicks, 0);
}

#[test]
fn initial_held_keys_must_be_released() {
    let mut c = Controller::new(&Preferences::default(), true, true);
    let mut log = vec![];
    assert!(!c.tick(controls(Some(TARGET), true, true, false), ms(0), &mut log));
    assert!(!c.enabled);
    c.tick(controls(Some(TARGET), false, false, false), ms(16), &mut log);
    c.tick(controls(Some(TARGET), true, true, false), ms(32), &mut log);
    assert_eq!(c.phase, Phase::Ready);
    c.tick(controls(Some(TARGET), false, true, false), ms(48), &mut log);
    assert_eq!(c.phase, Phase::Ready);
}

#[test]
fn held_mouse_timeout_and_chain_click_limit() {
    let mut h = Harness::new();
    h.arm();
    h.normal(false, true);
    h.now += 3100;
    assert!(!h.normal(false, true));
    assert_eq!(h.controller.phase, Phase::Ready);
    h.normal(false, false);
    h.manual_attack();
    let clicks = Cell::new(0);
    for _ in 0..MAX_AUTOMATIC_CLICKS {
        h.now += 300;
        for flame in [false, false, true, true] {
            assert!(h.normal(false, false));
            submit_cue(&mut h.controller, flame, ms(h.now), true, || {
                clicks.set(clicks.get() + 1); true
            }, &mut h.log);
        }
    }
    assert!(!h.normal(false, false));
    assert_eq!(h.controller.phase, Phase::Ready);
    assert_eq!(clicks.get(), u32::from(MAX_AUTOMATIC_CLICKS));
}

#[test]
fn movement_distance_exact_boundary() {
    let mut h = Harness::new();
    h.arm(); h.manual_attack();
    assert!(h.step(controls(Some(Target { x: 300, ..TARGET }), false, false, false)));
    assert!(!h.step(controls(Some(Target { x: 301, ..TARGET }), false, false, false)));
}

#[test]
fn preferences_validation_and_overlay_positions() {
    let mut prefs = Preferences::default();
    prefs.exit_key = prefs.toggle_key;
    assert!(prefs.validate().is_err());
    prefs.exit_key = 12;
    prefs.movement_pixels = f64::NAN;
    assert!(prefs.validate().is_err());
    let rect = ClientRect { x: -1920, y: 0, width: 1920, height: 1080 };
    for corner in [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight] {
        let placed = overlay_placement(rect, corner, false).unwrap();
        assert!(placed.x >= rect.x && placed.x + placed.width <= rect.x + rect.width);
        assert!(placed.y >= rect.y && placed.y + placed.height <= rect.y + rect.height);
    }
    assert!(overlay_placement(ClientRect { width: 10, ..rect }, Corner::TopLeft, false).is_none());
}

fn labeled_frame(flame: bool) -> Frame {
    let mut rgb = vec![BACKGROUND_GRAY; RGB_LEN];
    rgb[..3].copy_from_slice(if flame { &[255,130,0] } else { &[255,255,255] });
    Frame { rgb: Some(rgb), elapsed_ms: 0, label: Some(if flame { Label::Flame } else { Label::Other }) }
}

#[test]
fn calibration_saves_hashes_not_raw_images() {
    let mut c = Calibration::default();
    let frames = (0..3).map(|_| labeled_frame(true)).chain((0..5).map(|_| labeled_frame(false))).collect();
    c.append(frames).unwrap();
    let p = c.train().unwrap();
    assert_eq!(p.counts(), (1,1));
    assert!(p.matches(c.current().unwrap().rgb.as_ref().unwrap()));
    assert!(p.to_json().unwrap().len() < 1000);
    c.navigate(100);
    assert!(!p.matches(c.current().unwrap().rgb.as_ref().unwrap()));
    c.navigate(-100);
    assert_eq!(c.index, 0);
}

#[test]
fn conflicting_labels_and_failed_frames_rejected() {
    let mut c = Calibration::default();
    let mut frames: Vec<_> = (0..8).map(|_| labeled_frame(true)).collect();
    for frame in &mut frames[3..] { frame.label = Some(Label::Other); }
    c.append(frames).unwrap();
    assert!(c.train().is_err());
    c.append(vec![Frame { rgb: None, elapsed_ms: 0, label: None }]).unwrap();
    assert!(c.mark(Some(Label::Flame)).is_err());
}

#[test]
fn recycled_window_with_different_process_ends_chain() {
    let mut h = Harness::new();
    h.arm();
    h.manual_attack();
    let changed = Target { process_id: TARGET.process_id + 1, ..TARGET };
    assert!(!h.step(controls(Some(changed), false, false, false)));
    assert_eq!(h.controller.phase, Phase::Ready);
    assert!(h.controller.enabled);
}

#[test]
fn sha256_preserves_python_hex_and_profile_matching() {
    // Independent Python hashlib vectors for 80x80 RGB buffers. The first
    // begins with a zero nibble, so unpadded hexadecimal cannot pass.
    let vectors = [
        (2u8, "0eee6624e1bbf83ed3931ad0e3fbb04932201a65c1f4dc4a6b078b8ed2907415"),
        (0u8, "17744bb6a4ed1d9d51d85d7eb645cde30352530d494233c434027f9e3193bae4"),
        (255u8, "bd720a5704fa8160ef0a7dc2e31c155e89d6a314b3b0fec0f52f5cb8075381c6"),
    ];
    for (value, expected) in vectors {
        let actual = fingerprint(&vec![value; RGB_LEN]).unwrap();
        assert_eq!(actual.len(), 64);
        assert_eq!(actual, expected);
    }
    let profile = Profile::new(
        [vectors[0].1.to_string()].into_iter().collect(),
        [vectors[1].1.to_string()].into_iter().collect(),
    ).unwrap();
    let reloaded = Profile::from_json(&profile.to_json().unwrap()).unwrap();
    assert!(reloaded.matches(&vec![2; RGB_LEN]));
    assert!(!reloaded.matches(&vec![0; RGB_LEN]));
    assert!(!reloaded.matches(&vec![255; RGB_LEN]));
}
