//! Native only. Refit from anonymous observations with the same predictors as the Wasm build.
use super::model::{Facts, Features, Vector, WEIGHTS, score};
use crate::matching::linkage::{IDENTIFY, OFFER};
use serde::Deserialize;

const N: usize = WEIGHTS.len();
const PAIRS: usize = 1782;
const FOLDS: u8 = 5;

#[derive(Deserialize)]
struct Group {
    facts: Facts,
    // Heading fold (5 = synthetic), positive pair group (0 = ungrouped),
    // ordinal target (reject, offer, identify), maximum Dice, multiplicity.
    examples: Vec<(u8, usize, u8, f64, f64)>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Grade {
    Reject,
    Offer,
    Strong,
}

// A fixed rule on the same observations, independent of labels, folds and fitted weights.
fn baseline(facts: &Facts) -> Grade {
    if !facts.exact {
        Grade::Reject
    } else if facts.same || facts.shared && (facts.publisher || facts.dated) {
        Grade::Strong
    } else {
        Grade::Offer
    }
}

struct Example {
    fold: u8,
    pair: usize,
    target: u8,
    weight: f64,
    baseline: Grade,
    features: Vector,
}

fn corpus() -> Vec<Example> {
    let mut all = Vec::new();
    for line in include_str!("../../../../../tests/data/linkage.jsonl").lines() {
        let group: Group = serde_json::from_str(line).unwrap();
        let baseline = baseline(&group.facts);
        for (fold, pair, target, overlap, weight) in group.examples {
            assert!(fold < FOLDS || fold == FOLDS && pair == 0);
            all.push(Example {
                fold,
                pair,
                target,
                weight,
                baseline,
                features: group.facts.features(overlap),
            });
        }
    }
    all
}

// The L2 term makes the curvature positive definite. Eliminate one column at a time.
fn step(mut curvature: [Vector; N], mut gradient: Vector) -> Vector {
    for i in 0..N {
        let current = gradient[i];
        let (done, rest) = curvature.split_at_mut(i + 1);
        let pivot = &done[i];
        for (row, error) in rest.iter_mut().zip(&mut gradient[i + 1..]) {
            let ratio = row[i] / pivot[i];
            for (value, &coefficient) in row[i + 1..].iter_mut().zip(&pivot[i + 1..]) {
                *value -= ratio * coefficient;
            }
            *error -= ratio * current;
        }
    }
    for i in (0..N).rev() {
        for j in i + 1..N {
            gradient[i] -= curvature[i][j] * gradient[j];
        }
        gradient[i] /= curvature[i][i];
    }
    gradient
}

fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

#[derive(Default)]
enum Penalty {
    None,
    #[default]
    L2,
    L2WithContrast(f64),
}

fn regularize(weights: &Vector, gradient: &mut Vector, curvature: &mut [Vector; N]) {
    let penalties = Features {
        intercept: Penalty::None,
        stated_edition: Penalty::L2WithContrast(1.0),
        different_revision: Penalty::L2WithContrast(-1.0),
        publication_date: Penalty::L2WithContrast(1.0),
        ..Features::default()
    };
    for (i, penalty) in penalties.vector().into_iter().enumerate() {
        if matches!(penalty, Penalty::None) {
            continue;
        }
        gradient[i] = 0.22 * weights[i];
        curvature[i][i] = 0.22;
        if let Penalty::L2WithContrast(direction) = penalty {
            let p = sigmoid(2.5 - direction * weights[i]);
            gradient[i] -= 75.0 * direction * p;
            curvature[i][i] += 75.0 * p * (1.0 - p);
        }
    }
}

// Minimize the two cumulative logistic losses with fixed cuts -1.5 and +1.5.
fn train(data: &[&Example]) -> Vector {
    let mut weights = [0.0; N];
    for _ in 0..60 {
        let mut gradient = [0.0; N];
        let mut curvature = [[0.0; N]; N];
        regularize(&weights, &mut gradient, &mut curvature);
        for row in data {
            let value = score(&row.features, &weights);
            let (lo, hi) = (sigmoid(value + 1.5), sigmoid(value - 1.5));
            let error = (lo + hi - f64::from(row.target)) * row.weight;
            let variance = (lo * (1.0 - lo) + hi * (1.0 - hi)) * row.weight;
            for (i, &x) in row.features.iter().enumerate() {
                if x != 0.0 {
                    gradient[i] += error * x;
                    for (h, y) in curvature[i].iter_mut().zip(&row.features) {
                        *h += variance * x * y;
                    }
                }
            }
        }
        let delta = step(curvature, gradient);
        let norm = delta.iter().map(|x| x.abs()).fold(0.0, f64::max);
        if norm < 1e-8 {
            return weights;
        }
        let scale = (2.0 / norm).min(1.0);
        for (w, change) in weights.iter_mut().zip(delta) {
            *w -= scale * change;
        }
    }
    panic!("ordinal fit did not converge");
}

fn fit(data: &[Example], holdout: Option<u8>) -> Vector {
    let mut training: Vec<_> = data
        .iter()
        .filter(|row| Some(row.fold) != holdout)
        .collect();
    let first = train(&training);
    // A real pair may have multiple readings. Only a best one needs to be positive.
    let mut best = [f64::NEG_INFINITY; PAIRS + 1];
    for row in &training {
        if row.pair != 0 {
            best[row.pair] = best[row.pair].max(score(&row.features, &first));
        }
    }
    training.retain(|row| row.pair == 0 || score(&row.features, &first) == best[row.pair]);
    train(&training)
}

#[test]
fn shipped_model_reproduces_the_ordinal_fit() {
    let data = corpus();
    let weights = fit(&data, None).map(|w| (w * 10000.0).round() / 10000.0);
    assert_eq!(weights, WEIGHTS);
}

#[derive(Default)]
struct Metrics {
    offered: usize,
    identified: usize,
    false_strong: f64,
    negatives: f64,
}

fn evaluate(name: &str, data: &[Example], predict: impl Fn(&Example) -> Grade) -> Metrics {
    let mut positives = [None; PAIRS];
    let mut result = Metrics::default();
    for row in data.iter().filter(|row| row.fold < FOLDS) {
        let grade = predict(row);
        if row.pair == 0 {
            result.negatives += row.weight;
            if grade == Grade::Strong {
                result.false_strong += row.weight;
            }
        } else {
            let (fold, best) = positives[row.pair - 1].get_or_insert((row.fold, grade));
            assert_eq!(*fold, row.fold, "readings of one pair span folds");
            *best = (*best).max(grade);
        }
    }
    for pair in positives {
        let (_, best) = pair.expect("missing held-out pair");
        result.offered += usize::from(best >= Grade::Offer);
        result.identified += usize::from(best == Grade::Strong);
    }
    println!(
        "{name}: {}/{PAIRS} offered, {}/{PAIRS} strong; {}/{} negative readings strong",
        result.offered, result.identified, result.false_strong, result.negatives
    );
    result
}

#[test]
fn held_out_headings_separate_work_matches_from_negatives() {
    let data = corpus();
    let rules = evaluate("rules", &data, |row| row.baseline);
    let weights: [_; FOLDS as usize] = std::array::from_fn(|fold| fit(&data, Some(fold as u8)));
    let model = evaluate("model", &data, |row| {
        let value = score(&row.features, &weights[usize::from(row.fold)]);
        assert!(value.is_finite());
        if value >= IDENTIFY {
            Grade::Strong
        } else if value >= OFFER {
            Grade::Offer
        } else {
            Grade::Reject
        }
    });
    assert!(model.offered * 100 >= PAIRS * 99 && model.identified * 100 >= PAIRS * 95);
    assert!(model.false_strong * 1000.0 < model.negatives);
    assert!(model.offered >= rules.offered && model.identified > rules.identified);
}
