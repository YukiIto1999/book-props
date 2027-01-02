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

// One column order for observations, fitted weights and training constraints.
// Only the resulting numeric arrays enter the dot product.
macro_rules! columns {
    ($($name:ident: $weight:literal),+ $(,)?) => {
        pub(super) type Vector<T = f64> = [T; [$($weight),+].len()];
        pub(super) const WEIGHTS: Vector = [$($weight),+];

        #[cfg_attr(test, derive(Default))]
        pub(super) struct Features<T> {
            $(pub $name: T),+
        }

        impl<T> Features<T> {
            pub(super) fn vector(self) -> Vector<T> {
                [$(self.$name),+]
            }
        }
    };
}

// Fitted, not policy thresholds. The native calibration test regenerates every coefficient.
columns! {
    intercept: -5.6716,
    overlap: 0.1465,
    recognizable: 5.3869,
    specific: 2.8181,
    whole: 9.6158,
    foreign_month: 2.8755,
    foreign_team: 6.7975,
    complete_dated: 1.8192,
    publication_date: 1.0417,
    shared_credit: 0.1889,
    stated_edition: 1.9452,
    extra_number: -1.4046,
    dated_number: -3.8015,
    unexplained_number: -4.6586,
    subtitle_without_publisher: -2.3708,
    neighboring_work: -10.6173,
    replaced_words: -4.5685,
    notes: -3.8896,
    different_revision: -1.3954,
    different_revision_fragment: -4.2981,
    distant_fragment: -6.7818,
    distant_notes: -5.8135,
    lengthened: -2.3069,
    uncertain_claim: -2.6229,
    conflicting_metadata: -6.0937,
    unsupported_claim: -1.3272,
    different_kinds: -1.7057,
    collective: -5.2756,
}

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
        Features {
            intercept: 1.0,
            // Correlated ways of recognizing a title count once, not once per spelling.
            overlap: if whole { 0.0 } else { overlap },
            recognizable: flag(!whole && recognizable),
            specific: flag(!whole && specific && !near),
            whole: flag(whole),
            foreign_month: flag(self.foreign && self.publisher && self.month && self.same),
            foreign_team: flag(self.foreign && self.publisher && self.joint && self.dated),
            complete_dated: flag(!whole && self.complete && self.dated),
            publication_date: flag(self.dated),
            shared_credit: flag(self.shared),
            // Two books of a series may share an edition, which their notes tell apart.
            stated_edition: flag(self.numbered && !uncertain && !self.notes),
            // Unpaired numbers, replaced words and adjacent works in a series.
            extra_number: flag(extra_number),
            dated_number: flag(extra_number && self.dated),
            unexplained_number: flag(
                one_sided
                    && !(self.serial
                        || self.titled_volume
                        || self.gapped && self.anchored
                        || self.abridged
                        || self.held),
            ),
            subtitle_without_publisher: flag(subtitle && !self.publisher && !near),
            neighboring_work: flag(self.sibling || self.series || self.inserted || self.later),
            replaced_words: flag(self.replaced && !near && !subtitle),
            notes: flag(self.notes),
            // Publication contrasts; a missing credit is never a shared one.
            different_revision: flag(self.different && claim && !near),
            different_revision_fragment: flag(self.different && !whole && !near && !self.prefixed),
            distant_fragment: flag(self.distant && !full_heading),
            distant_notes: flag(self.distant && self.notes),
            lengthened: flag(self.lengthened && !self.month),
            uncertain_claim: flag(uncertain && claim),
            conflicting_metadata: flag(
                self.collective && !self.publisher || self.changed && !self.joint && !claim,
            ),
            unsupported_claim: flag(unsupported) * (flag(claim) + flag(whole)),
            different_kinds: flag(self.kinds && !self.volumes && !self.dated),
            collective: flag(self.collective),
        }
        .vector()
    }
}
