//! Work identity, not edition identity. A single ordinal logistic score for all readings.
//! L2 fit on 1,782 ISBN-paired listings, augmented with missing-field and sibling contrasts.
//! Coefficients are adjacent to their inputs; no literal titles, names or identifiers enter the fit.

use super::super::{Credit, Imprint, Signals, When};
use super::Numbers;

impl Signals {
    pub(in crate::matching::linkage) fn score(&self) -> f64 {
        let flag = |on: bool| f64::from(u8::from(on));
        let t = &self.title;
        let whole = t.whole();
        let near = t.truncated || t.respelled;
        let equivalent = t.held || t.anchored();
        let reading = t.abridged || t.heading || t.parallel || t.clipped;
        // A claim here means that the title or an alternative reading covers the work.
        let claim = whole || reading || equivalent;
        let same_volume = t.volumes == Some(true);
        let one_sided = t.numbers == Numbers::OneSide && !(t.named_part || same_volume || near);
        let publisher = self.imprint == Imprint::Same;
        let dated = self.when.dated();
        let month = matches!(self.when, When::Day | When::Month);
        let credited = self.credit.shared() || self.credit == Credit::Anonymous;
        let collective = self.credit == Credit::Collective;
        let unsupported = !(credited || publisher || dated || self.numbered);
        let subtitle = t.same_proper && !t.complete() && !t.exact;
        let fragment =
            t.gapped || t.covers || t.extended || t.prefixed || t.titled_volume || t.serial;
        let similar = t.body.dice >= super::ALIKE && !t.replaced;
        let dated_team = self.joint && dated && t.complete();

        // Correlated ways of recognizing one title count once, not once per spelling.
        let title = if whole {
            9.6473
        } else {
            let recognizable = reading
                || equivalent
                || t.sounds()
                || dated_team
                || fragment
                || near
                || subtitle
                || similar;
            let specific = reading
                || t.sounds()
                || dated_team
                || equivalent && self.credit.shared() && publisher;
            0.1458 * t.body.dice.max(t.full.dice)
                + 5.3958 * flag(recognizable)
                + 2.8399 * flag(specific && !near)
                + 1.8198 * flag(t.complete() && dated)
        };
        let uncertain = (self.manual || self.credit == Credit::Clash || t.unsupported) && !dated;
        let extra_number = (t.serial || t.titled_volume || one_sided) && !near;
        let supporting = 2.8808
            * flag(t.foreign && publisher && month && self.credit == Credit::Same)
            + 6.8004 * flag(t.foreign && publisher && self.joint && dated)
            + 1.028 * flag(dated)
            + 0.201 * flag(credited)
            + 1.9384 * flag(self.numbered && !uncertain);
        // Repeated words in a series and numbers on just one side weaken the match.
        let ambiguity = 1.4135 * flag(extra_number)
            + 3.8095 * flag(extra_number && dated)
            + 4.6641
                * flag(
                    one_sided
                        && !(t.serial
                            || t.titled_volume
                            || t.gapped && t.anchored()
                            || t.abridged
                            || t.held),
                )
            + 2.3771 * flag(subtitle && !publisher && !near)
            + 10.6407 * flag(t.sibling || t.series_only || t.inserted || t.unnumbered_later)
            + 4.5798 * flag(t.replaced && !near && !subtitle)
            + 3.9024 * flag(t.notes)
            + 1.7144 * flag(t.kinds.contains(&true) && !same_volume && !dated)
            + 2.6282 * flag(uncertain && claim)
            + 5.302 * flag(collective)
            + 1.4148 * flag(unsupported) * (flag(claim) + flag(whole))
            + 2.3723 * flag(t.lengthened && self.credit != Credit::Anonymous && !month);
        let publication = 1.6347 * flag(self.different_edition && claim && !near)
            + 4.1497 * flag(self.different_edition && !whole && !near && !t.prefixed)
            + 6.8122 * flag(self.when.distant() && !whole)
            + 5.8308 * flag(self.when.distant() && t.notes)
            + 6.0971
                * flag(
                    collective && !publisher
                        || self.imprint == Imprint::Different && !self.joint && !claim,
                );
        -5.676 + title + supporting - ambiguity - publication
    }
}
