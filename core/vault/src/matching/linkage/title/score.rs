//! Project each reading onto the observations retained in the calibration corpus.
//! No titles, bylines, identifiers, or edition decisions enter the model.
#[cfg(test)]
mod calibration;
mod model;

use super::super::{Credit, Imprint, Signals, When};
use super::comparison::Numbers;
use model::Facts;

impl Signals {
    fn facts(&self) -> Facts {
        let t = &self.title;
        let publisher = self.imprint == Imprint::Same;
        let dated = self.when.dated();
        let section = t.section && self.credit.shared() && publisher && self.when == When::Day;
        Facts {
            exact: t.exact,
            part: t.named_part || section,
            translation: t.translation && publisher && dated,
            complete: t.complete(),
            anchored: t.anchored(),
            sounds: t.sounds(),
            abridged: t.abridged,
            heading: t.heading,
            parallel: t.parallel,
            clipped: t.clipped,
            held: t.held,
            covers: t.covers,
            extended: t.extended,
            gapped: t.gapped,
            prefixed: t.prefixed,
            serial: t.serial,
            titled_volume: t.titled_volume,
            volumes: t.volumes == Some(true),
            one: t.numbers == Numbers::OneSide,
            first: t.numbers == Numbers::First,
            later: t.unnumbered_later,
            replaced: t.replaced,
            sibling: t.sibling,
            series: t.series_only,
            inserted: t.inserted,
            respelled: t.respelled,
            truncated: t.truncated,
            // A manufacturer's listing surrounds the heading with brand and format.
            lengthened: t.lengthened && !self.maker,
            proper: t.same_proper,
            notes: t.notes,
            unsupported: t.unsupported,
            foreign: t.foreign,
            kinds: t.kinds.contains(&true) && !(t.annual && t.exact),
            similar: t.body.dice >= super::ALIKE,
            manual: self.manual,
            different: self.different_edition,
            numbered: self.numbered,
            shared: self.credit.shared(),
            same: self.credit.complete(),
            clash: self.credit == Credit::Clash,
            collective: self.credit == Credit::Collective,
            joint: self.joint,
            publisher,
            changed: self.imprint == Imprint::Different,
            dated,
            distant: self.when.distant(),
            month: matches!(self.when, When::Day | When::Month),
        }
    }

    pub(in crate::matching::linkage) fn score(&self) -> f64 {
        let overlap = self.title.body.dice.max(self.title.full.dice);
        self.facts().predict(overlap)
    }
}
