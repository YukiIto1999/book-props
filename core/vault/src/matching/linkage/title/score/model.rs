//! Work similarity only. Both fitting and production use this feature map and dot product.
//! The corpus stores observations before interactions, not scores or title strings.

#[cfg_attr(
    test,
    derive(Default, serde::Deserialize),
    serde(default, deny_unknown_fields)
)]
pub(super) struct Facts {
    pub exact: bool,
    pub part: bool,
    pub translation: bool,
    pub complete: bool,
    pub anchored: bool,
    pub sounds: bool,
    pub abridged: bool,
    pub heading: bool,
    pub parallel: bool,
    pub clipped: bool,
    pub held: bool,
    pub covers: bool,
    pub extended: bool,
    pub gapped: bool,
    pub prefixed: bool,
    pub serial: bool,
    pub titled_volume: bool,
    pub volumes: bool,
    pub one: bool,
    pub first: bool,
    pub later: bool,
    pub replaced: bool,
    pub sibling: bool,
    pub series: bool,
    pub inserted: bool,
    pub respelled: bool,
    pub truncated: bool,
    pub lengthened: bool,
    pub proper: bool,
    pub notes: bool,
    pub unsupported: bool,
    pub foreign: bool,
    pub kinds: bool,
    pub similar: bool,
    pub manual: bool,
    pub different: bool,
    pub numbered: bool,
    pub shared: bool,
    pub same: bool,
    pub clash: bool,
    pub collective: bool,
    pub joint: bool,
    pub publisher: bool,
    pub changed: bool,
    pub dated: bool,
    pub distant: bool,
    pub month: bool,
}

pub(super) type Vector = [f64; 28];

// Fitted, not policy thresholds. The native calibration test regenerates every coefficient.
pub(super) const WEIGHTS: Vector = [
    -5.6716, 0.1465, 5.3869, 2.8181, 9.6158, 2.8755, 6.7975, 1.8192, 1.0417, 0.1889, 1.9452,
    -1.4046, -3.8015, -4.6586, -2.3708, -10.6173, -4.5685, -3.8896, -1.3954, -4.2981, -6.7818,
    -5.8135, -2.3069, -2.6229, -6.0937, -1.3272, -1.7057, -5.2756,
];

pub(super) fn score(features: &Vector, weights: &Vector) -> f64 {
    features.iter().zip(weights).map(|(x, w)| x * w).sum()
}

impl Facts {
    pub(super) fn predict(&self, overlap: f64) -> f64 {
        score(&self.features(overlap), &WEIGHTS)
    }

    pub(super) fn features(&self, overlap: f64) -> Vector {
        let flag = |on: bool| f64::from(u8::from(on));
        let whole = self.exact || self.part || self.translation;
        let near = self.truncated || self.respelled;
        let equivalent = self.held || self.anchored;
        let reading = self.abridged || self.heading || self.parallel || self.clipped;
        let claim = whole || reading || equivalent;
        let one_sided = self.one && !(self.part || self.volumes || near);
        let extra_number = (self.serial || self.titled_volume || one_sided) && !near;
        let unsupported = !(self.shared || self.publisher || self.dated || self.numbered);
        let subtitle = self.proper && !self.complete && !self.exact;
        let fragment = self.gapped
            || self.covers
            || self.extended
            || self.prefixed
            || self.titled_volume
            || self.serial;
        let dated_team = self.joint && self.dated && self.complete;
        let recognizable = reading
            || equivalent
            || self.sounds
            || dated_team
            || fragment
            || near
            || subtitle
            || self.similar && !self.replaced;
        let specific =
            reading || self.sounds || dated_team || equivalent && self.shared && self.publisher;
        let uncertain = (self.manual || self.clash || self.unsupported) && !self.dated;
        let full_heading =
            whole || self.proper && self.abridged && self.same && !extra_number && !self.first;
        [
            1.0,
            // Correlated ways of recognizing a title count once, not once per spelling.
            if whole { 0.0 } else { overlap },
            flag(!whole && recognizable),
            flag(!whole && specific && !near),
            flag(whole),
            flag(self.foreign && self.publisher && self.month && self.same),
            flag(self.foreign && self.publisher && self.joint && self.dated),
            flag(!whole && self.complete && self.dated),
            flag(self.dated),
            flag(self.shared),
            flag(self.numbered && !uncertain),
            // Unpaired numbers, replaced words and adjacent works in a series.
            flag(extra_number),
            flag(extra_number && self.dated),
            flag(
                one_sided
                    && !(self.serial
                        || self.titled_volume
                        || self.gapped && self.anchored
                        || self.abridged
                        || self.held),
            ),
            flag(subtitle && !self.publisher && !near),
            flag(self.sibling || self.series || self.inserted || self.later),
            flag(self.replaced && !near && !subtitle),
            flag(self.notes),
            // Publication contrasts; a missing credit is never a shared one.
            flag(self.different && claim && !near),
            flag(self.different && !whole && !near && !self.prefixed),
            flag(self.distant && !full_heading),
            flag(self.distant && self.notes),
            flag(self.lengthened && !self.month),
            flag(uncertain && claim),
            flag(self.collective && !self.publisher || self.changed && !self.joint && !claim),
            flag(unsupported) * (flag(claim) + flag(whole)),
            flag(self.kinds && !self.volumes && !self.dated),
            flag(self.collective),
        ]
    }
}
