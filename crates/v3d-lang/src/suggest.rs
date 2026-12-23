/// Names close to `word`, best first: small edit distance, or one is a prefix of the other
/// (`radius` suggests `r`).
pub fn closest<'a>(word: &str, names: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut scored: Vec<(usize, &str)> = names
        .into_iter()
        .filter_map(|n| {
            let d = distance(word, n);
            let prefix = n.len() < word.len() && word.starts_with(n)
                || word.len() < n.len() && n.starts_with(word);
            let limit = 2.max(word.len() / 3);
            (d <= limit || prefix).then_some((if prefix { d.min(1) } else { d }, n))
        })
        .collect();
    scored.sort();
    scored.dedup();
    scored.into_iter().map(|(_, n)| n).collect()
}

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typos_and_long_forms_find_the_short_name() {
        assert_eq!(
            closest("cylindr", ["cylinder", "cone", "box"]),
            vec!["cylinder"]
        );
        assert_eq!(closest("radius", ["r", "h", "d"]), vec!["r"]);
        assert_eq!(closest("diameter", ["r", "h", "d"]), vec!["d"]);
        assert!(closest("zzzzzz", ["box", "sphere"]).is_empty());
    }
}
