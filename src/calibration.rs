//! Optional in-memory recording of the independently rendered cursor.
//! Raw images never leave memory; saved calibration contains hashes only.
use crate::{profile::{fingerprint, Profile}, settings::*};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label { Flame, Other }

pub struct Frame {
    pub rgb: Option<Vec<u8>>,
    pub elapsed_ms: u64,
    pub label: Option<Label>,
}

#[derive(Default)]
pub struct Calibration {
    frames: Vec<Frame>,
    pub index: usize,
    clip_starts: Vec<usize>,
}

impl Calibration {
    pub fn append(&mut self, mut frames: Vec<Frame>) -> Result<(), String> {
        if frames.is_empty() { return Err("No samples captured.".into()); }
        if self.frames.len() + frames.len() > MAX_STORED_FRAMES {
            return Err("Sample limit reached. Clear recordings before recording again.".into());
        }
        self.index = self.frames.len();
        self.clip_starts.push(self.index);
        self.frames.append(&mut frames);
        Ok(())
    }

    pub fn total(&self) -> usize { self.frames.len() }
    pub fn current(&self) -> Option<&Frame> { self.frames.get(self.index) }
    pub fn navigate(&mut self, delta: isize) {
        self.index = self.index.saturating_add_signed(delta).min(self.total().saturating_sub(1));
    }
    pub fn navigate_clip(&mut self, delta: isize) {
        if self.clip_starts.is_empty() { return; }
        let clip = self.clip_starts.partition_point(|start| *start <= self.index).saturating_sub(1);
        let next = clip.saturating_add_signed(delta).min(self.clip_starts.len() - 1);
        self.index = self.clip_starts[next];
    }
    pub fn mark(&mut self, label: Option<Label>) -> Result<(), String> {
        let frame = self.frames.get_mut(self.index).ok_or("Record samples first.")?;
        if label.is_some() && frame.rgb.is_none() {
            return Err("Cursor drawing failed for this frame; it cannot be labeled.".into());
        }
        frame.label = label;
        Ok(())
    }
    pub fn counts(&self) -> (usize, usize) {
        let flame = self.frames.iter().filter(|x| x.label == Some(Label::Flame)).count();
        let other = self.frames.iter().filter(|x| x.label == Some(Label::Other)).count();
        (flame, other)
    }
    pub fn train(&self) -> Result<Profile, String> {
        let (flame, other) = self.counts();
        if flame < MIN_FLAME_SAMPLES || other < MIN_OTHER_SAMPLES {
            return Err(format!("Label at least {MIN_FLAME_SAMPLES} flame and {MIN_OTHER_SAMPLES} other frames."));
        }
        let mut positive = BTreeSet::new();
        let mut negative = BTreeSet::new();
        for frame in &self.frames {
            if let (Some(label), Some(rgb)) = (frame.label, frame.rgb.as_ref()) {
                let hash = fingerprint(rgb)?;
                match label {
                    Label::Flame => {
                        if rgb.chunks_exact(3).all(|pixel| pixel == &rgb[..3]) {
                            return Err("A flame sample is blank. Choose a visible flame.".into());
                        }
                        positive.insert(hash);
                    }
                    Label::Other => { negative.insert(hash); }
                }
            }
        }
        Profile::new(positive, negative)
    }
    pub fn clear(&mut self) { *self = Self::default(); }
}
