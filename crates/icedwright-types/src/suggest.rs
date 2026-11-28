//! Nearest-name suggestions for parse errors.

const MAX_SUGGESTIONS: usize = 3;

/// Up to three candidates nearest to `wanted` by case-insensitive edit distance, nearest first.
pub(crate) fn nearest(
    wanted: &str,
    candidates: impl IntoIterator<Item = &'static str>,
) -> Vec<&'static str> {
    let wanted = wanted.to_lowercase();
    let limit = (wanted.chars().count() / 3).max(1);
    let mut scored: Vec<(usize, &'static str)> = candidates
        .into_iter()
        .map(|candidate| (distance(&wanted, &candidate.to_lowercase()), candidate))
        .filter(|(score, _)| *score <= limit)
        .collect();
    scored.sort();
    scored.dedup_by(|a, b| a.1 == b.1);
    scored
        .into_iter()
        .take(MAX_SUGGESTIONS)
        .map(|(_, name)| name)
        .collect()
}

/// "; did you mean `A`, `B` or `C`?", or nothing when there are no suggestions.
pub(crate) fn did_you_mean(suggestions: &[&str]) -> String {
    let quoted: Vec<String> = suggestions.iter().map(|s| format!("`{s}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [only] => format!("; did you mean {only}?"),
        [rest @ .., last] => format!("; did you mean {} or {last}?", rest.join(", ")),
    }
}

/// Edit distance counting an adjacent swap as one edit, so `Shfit` is one away from `Shift`.
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let width = b.len() + 1;
    let mut table: Vec<usize> = vec![0; (a.len() + 1) * width];
    let at = |i: usize, j: usize| i * width + j;
    for i in 0..=a.len() {
        table[at(i, 0)] = i;
    }
    for j in 0..=b.len() {
        table[at(0, j)] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (table[at(i - 1, j)] + 1)
                .min(table[at(i, j - 1)] + 1)
                .min(table[at(i - 1, j - 1)] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(table[at(i - 2, j - 2)] + 1);
            }
            table[at(i, j)] = best;
        }
    }
    table[at(a.len(), b.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_counts_edits() {
        assert_eq!(distance("", ""), 0);
        assert_eq!(distance("entr", "enter"), 1);
        assert_eq!(distance("escpae", "escape"), 1);
        assert_eq!(distance("ecsape", "escapx"), 2);
        assert_eq!(distance("shfit", "shift"), 1);
        assert_eq!(distance("abc", ""), 3);
    }

    #[test]
    fn nearest_is_case_insensitive_and_ordered() {
        let names = ["Enter", "End", "Escape", "Tab"];
        assert_eq!(nearest("enter", names), vec!["Enter"]);
        assert_eq!(nearest("Ent", names), vec!["End"]);
        assert_eq!(nearest("Escapee", names), vec!["Escape"]);
        assert_eq!(nearest("En", ["Enter", "End", "En"]), vec!["En", "End"]);
        assert!(nearest("Zzzzzz", names).is_empty());
    }

    #[test]
    fn nearest_keeps_at_most_three() {
        let names = ["Aa", "Ab", "Ac", "Ad"];
        assert_eq!(nearest("A", names).len(), 3);
    }

    #[test]
    fn did_you_mean_lists_names() {
        assert_eq!(did_you_mean(&[]), "");
        assert_eq!(did_you_mean(&["A"]), "; did you mean `A`?");
        assert_eq!(did_you_mean(&["A", "B"]), "; did you mean `A` or `B`?");
        assert_eq!(
            did_you_mean(&["A", "B", "C"]),
            "; did you mean `A`, `B` or `C`?"
        );
    }
}
