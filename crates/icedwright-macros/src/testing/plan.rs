//! Turning a matrix into its combinations: the product less any `exclude`, or an all-pairs
//! set, each named after the axes that vary.

use std::collections::BTreeSet;

use super::args::Matrix;
use super::axis::{Axis, Value};

/// One generated test: a value for each listed axis, and its name.
#[derive(Debug, Clone)]
pub struct Combination {
    pub values: Vec<Value>,
    pub name: String,
    /// The axes in the name, which also name the combination's snapshots.
    pub varied: Vec<Axis>,
}

/// The combinations of a matrix, with the size of the full product for the doc comment.
#[derive(Debug, Clone)]
pub struct Plan {
    pub combinations: Vec<Combination>,
    pub product: usize,
}

pub fn plan(matrix: &Matrix) -> syn::Result<Plan> {
    let lists: Vec<&[Value]> = matrix.axes.iter().map(|(_, v)| v.as_slice()).collect();
    let product: usize = lists.iter().map(|values| values.len()).product();
    let allowed: Vec<Vec<usize>> = indices(&lists)
        .into_iter()
        .filter(|choice| !excluded(matrix, &lists, choice))
        .collect();
    if allowed.is_empty() {
        return Err(syn::Error::new(
            matrix.span,
            "every combination is excluded, so the matrix is empty",
        ));
    }
    let chosen = if matrix.pairwise {
        pairwise(&lists, &allowed)
    } else {
        allowed
    };
    // An axis is in the name when it varies; when none does, every listed axis is.
    let varying: Vec<bool> = lists.iter().map(|values| values.len() > 1).collect();
    let named: Vec<bool> = if varying.iter().any(|v| *v) {
        varying
    } else {
        vec![true; lists.len()]
    };
    let combinations: Vec<Combination> = chosen
        .iter()
        .map(|choice| {
            let values: Vec<Value> = choice
                .iter()
                .zip(&lists)
                .map(|(index, values)| values[*index].clone())
                .collect();
            let name = values
                .iter()
                .zip(&named)
                .filter(|(_, named)| **named)
                .map(|(value, _)| value.name())
                .collect::<Vec<_>>()
                .join("_");
            let varied = values
                .iter()
                .zip(&named)
                .filter(|(_, named)| **named)
                .map(|(value, _)| value.axis())
                .collect();
            Combination {
                values,
                name,
                varied,
            }
        })
        .collect();
    let mut seen = BTreeSet::new();
    for combination in &combinations {
        if !seen.insert(combination.name.clone()) {
            let span = combination.values.last().map_or(matrix.span, |v| v.span);
            return Err(syn::Error::new(
                span,
                format!(
                    "two combinations would both be named `{}`",
                    combination.name
                ),
            ));
        }
    }
    Ok(Plan {
        combinations,
        product,
    })
}

/// Every choice of one index per axis, in product order with the last axis fastest.
fn indices(lists: &[&[Value]]) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new()];
    for values in lists {
        out = out
            .into_iter()
            .flat_map(|prefix| {
                (0..values.len()).map(move |index| {
                    let mut next = prefix.clone();
                    next.push(index);
                    next
                })
            })
            .collect();
    }
    out
}

fn excluded(matrix: &Matrix, lists: &[&[Value]], choice: &[usize]) -> bool {
    let axes: Vec<Axis> = matrix.axes.iter().map(|(axis, _)| *axis).collect();
    matrix.excludes.iter().any(|exclude| {
        exclude.iter().all(|value| {
            axes.iter()
                .position(|axis| *axis == value.axis())
                .is_some_and(|slot| lists[slot][choice[slot]].same(value))
        })
    })
}

/// A pair of values on two axes: `(axis, index, axis, index)`, first axis lower.
type Pair = (usize, usize, usize, usize);

fn pairs_of(choice: &[usize]) -> impl Iterator<Item = Pair> + '_ {
    (0..choice.len())
        .flat_map(move |a| (a + 1..choice.len()).map(move |b| (a, choice[a], b, choice[b])))
}

/// A greedy all-pairs set: every pair of values that some allowed combination contains
/// appears in at least one chosen combination. Each round takes the allowed combination that
/// covers the most uncovered pairs, the earliest in product order on a tie, so the result is
/// the same on every run. The chosen set comes back in product order.
pub fn pairwise(lists: &[&[Value]], allowed: &[Vec<usize>]) -> Vec<Vec<usize>> {
    if lists.len() < 2 {
        return allowed.to_vec();
    }
    let mut uncovered: BTreeSet<Pair> = allowed.iter().flat_map(|c| pairs_of(c)).collect();
    let mut chosen: Vec<usize> = Vec::new();
    while !uncovered.is_empty() {
        let best = allowed
            .iter()
            .enumerate()
            .map(|(index, choice)| {
                let gain = pairs_of(choice).filter(|p| uncovered.contains(p)).count();
                (gain, std::cmp::Reverse(index))
            })
            .max();
        let Some((gain, std::cmp::Reverse(index))) = best else {
            break;
        };
        if gain == 0 {
            break;
        }
        for pair in pairs_of(&allowed[index]) {
            uncovered.remove(&pair);
        }
        chosen.push(index);
    }
    chosen.sort_unstable();
    chosen
        .into_iter()
        .map(|index| allowed[index].clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    fn matrix(tokens: proc_macro2::TokenStream) -> Matrix {
        syn::parse2(tokens).unwrap()
    }

    fn names(tokens: proc_macro2::TokenStream) -> Vec<String> {
        plan(&matrix(tokens))
            .unwrap()
            .combinations
            .into_iter()
            .map(|c| c.name)
            .collect()
    }

    #[test]
    fn names_join_the_axes_that_vary_in_axis_order() {
        assert_eq!(
            names(quote!(
                themes(Theme::Light, Theme::Dark),
                sizes(Size::Phone, Size::Custom(1024, 700)),
                scales(ScaleFactor::X1_25)
            )),
            vec![
                "phone_light",
                "phone_dark",
                "w1024h700_light",
                "w1024h700_dark"
            ]
        );
        assert_eq!(
            names(quote!(
                sizes(Size::Phone, Size::Desktop),
                themes(Theme::Dark),
                scales(ScaleFactor::ONE, ScaleFactor::X1_25),
                locales(Locale::AR, "pt-BR")
            ))[..3],
            ["phone_x1_ar", "phone_x1_pt_br", "phone_x1_25_ar"]
        );
    }

    #[test]
    fn a_single_combination_is_named_after_every_listed_axis() {
        assert_eq!(
            names(quote!(themes(Theme::Dark), sizes(Size::Tablet))),
            vec!["tablet_dark"]
        );
    }

    #[test]
    fn exclude_removes_matching_combinations() {
        assert_eq!(
            names(quote!(
                sizes(Size::Phone, Size::Desktop),
                scales(ScaleFactor::ONE, ScaleFactor::TWO),
                exclude(Size::Phone, ScaleFactor::TWO)
            )),
            vec!["phone_x1", "desktop_x1", "desktop_x2"]
        );
        let error = plan(&matrix(quote!(themes(Theme::Dark), exclude(Theme::Dark)))).unwrap_err();
        assert_eq!(
            error.to_string(),
            "every combination is excluded, so the matrix is empty"
        );
    }

    fn all_pairs_covered(lists: &[&[Value]], allowed: &[Vec<usize>], chosen: &[Vec<usize>]) {
        let wanted: BTreeSet<Pair> = allowed.iter().flat_map(|c| pairs_of(c)).collect();
        let got: BTreeSet<Pair> = chosen.iter().flat_map(|c| pairs_of(c)).collect();
        assert!(wanted.is_subset(&got), "{} axes", lists.len());
    }

    #[test]
    fn pairwise_covers_every_pair_and_is_stable() {
        let m = matrix(quote!(
            sizes(
                Size::Phone,
                Size::Tablet,
                Size::Desktop,
                Size::Custom(1024, 700)
            ),
            themes(Theme::Light, Theme::Dark),
            scales(ScaleFactor::ONE, ScaleFactor::X1_25, ScaleFactor::TWO),
            locales(Locale::EN_GB, Locale::AR, Locale::JA),
            pairwise
        ));
        let lists: Vec<&[Value]> = m.axes.iter().map(|(_, v)| v.as_slice()).collect();
        let allowed = indices(&lists);
        assert_eq!(allowed.len(), 72);
        let first = pairwise(&lists, &allowed);
        all_pairs_covered(&lists, &allowed, &first);
        // At least sizes times scales, and well under the product.
        assert!((12..=16).contains(&first.len()), "{}", first.len());
        for _ in 0..5 {
            assert_eq!(pairwise(&lists, &allowed), first);
        }
        let plan = plan(&m).unwrap();
        assert_eq!(plan.product, 72);
        assert_eq!(plan.combinations.len(), first.len());
    }

    #[test]
    fn pairwise_respects_excludes() {
        let m = matrix(quote!(
            sizes(Size::Phone, Size::Desktop),
            themes(Theme::Light, Theme::Dark),
            scales(ScaleFactor::ONE, ScaleFactor::TWO),
            exclude(Size::Phone, ScaleFactor::TWO),
            pairwise
        ));
        let names: Vec<String> = plan(&m)
            .unwrap()
            .combinations
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert!(
            names
                .iter()
                .all(|name| !name.starts_with("phone") || !name.ends_with("x2"))
        );
        let lists: Vec<&[Value]> = m.axes.iter().map(|(_, v)| v.as_slice()).collect();
        let allowed: Vec<Vec<usize>> = indices(&lists)
            .into_iter()
            .filter(|c| !excluded(&m, &lists, c))
            .collect();
        all_pairs_covered(&lists, &allowed, &pairwise(&lists, &allowed));
    }

    #[test]
    fn pairwise_over_one_axis_keeps_every_value() {
        assert_eq!(
            names(quote!(themes(Theme::Light, Theme::Dark), pairwise)),
            vec!["light", "dark"]
        );
    }
}
