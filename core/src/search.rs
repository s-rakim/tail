/// Scores how well `name` answers `query`. Higher is better, `None` is no match.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let q: Vec<char> = query.trim().to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    if q.is_empty() || q.len() > n.len() {
        return None;
    }
    let length_cost = (n.len() - q.len()).min(40) as i32;
    if q == n {
        return Some(1000);
    }
    if n.starts_with(&q) {
        return Some(900 - length_cost);
    }
    let starts_word = |i: usize| i == 0 || !n[i - 1].is_alphanumeric();
    let hits = n.windows(q.len()).enumerate().filter(|(_, w)| *w == q.as_slice());
    let (mut word, mut inner) = (false, false);
    for (i, _) in hits {
        inner = true;
        word |= starts_word(i);
    }
    if word {
        return Some(800 - length_cost);
    }
    let initials: Vec<char> = (0..n.len()).filter(|&i| starts_word(i) && n[i].is_alphanumeric()).map(|i| n[i]).collect();
    if q.len() > 1 && initials.starts_with(&q) {
        return Some(760 - length_cost);
    }
    if inner {
        return Some(600 - length_cost);
    }
    if q.len() < 3 {
        return None;
    }
    // Letters in order with gaps, as long as they aren't scattered everywhere.
    let (mut at, mut first, mut gaps) = (0, None, 0);
    for c in &q {
        let next = n[at..].iter().position(|x| x == c)? + at;
        if first.is_none() {
            first = Some(next);
        } else {
            gaps += next - at;
        }
        at = next + 1;
    }
    let tidy = starts_word(first?) && gaps <= q.len() + 2;
    tidy.then(|| 300 - gaps as i32 * 10 - length_cost)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_the_way_people_type() {
        let ranked = ["Visual Studio Code", "Codec Pack", "Barcode", "Code"];
        let mut by: Vec<_> = ranked.iter().filter_map(|n| score("code", n).map(|s| (s, *n))).collect();
        by.sort_by(|a, b| b.0.cmp(&a.0));
        let names: Vec<_> = by.iter().map(|x| x.1).collect();
        assert_eq!(names, ["Code", "Codec Pack", "Visual Studio Code", "Barcode"]);
    }

    #[test]
    fn initials_and_gaps() {
        assert!(score("vsc", "Visual Studio Code").unwrap() > 700);
        assert!(score("spfy", "Spotify").is_some());
        assert_eq!(score("xyz", "Spotify"), None);
        assert_eq!(score("", "Spotify"), None);
        assert_eq!(score("clc", "Microsoft Classic Something"), None);
    }

    #[test]
    fn handles_other_alphabets() {
        assert_eq!(score("éc", "École"), Some(900 - 3));
        assert!(score("над", "Мои Надписи").is_some());
    }
}
