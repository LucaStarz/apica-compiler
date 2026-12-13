//! "Did you mean" hints: the known name that looks the most like a misspelled one.

/// The candidate closest to `name`, if it is close enough to be a misspelling of it: the same
/// letters in another case, else at most a third of them changed, added, removed or swapped.
pub fn closest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let typed: Vec<char> = name.to_lowercase().chars().collect();
    let most = (typed.len() / 3).max(1);
    candidates
        .into_iter()
        .filter(|candidate| *candidate != name)
        .filter_map(|candidate| {
            let known: Vec<char> = candidate.to_lowercase().chars().collect();
            let distance = distance(&typed, &known, most)?;
            // One or two letters have nothing left in common with a single change.
            (distance < typed.len().min(known.len())).then_some((distance, candidate))
        })
        .min()
        .map(|(_, candidate)| candidate)
}

/// `, did you mean \`X\`?` to write after a message about the unknown `name`, empty when no
/// candidate looks like it.
pub fn hint<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> String {
    closest(name, candidates).map_or_else(String::new, did_you_mean)
}

pub fn did_you_mean(name: &str) -> String {
    format!(", did you mean `{name}`?")
}

/// Number of letters to change, add, remove or swap with the next one to go from `left` to
/// `right`, `None` above `most`.
fn distance(left: &[char], right: &[char], most: usize) -> Option<usize> {
    if left.len().abs_diff(right.len()) > most {
        return None;
    }
    let mut before_previous = vec![0; right.len() + 1];
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current = previous.clone();
    for (i, letter) in left.iter().enumerate() {
        current[0] = i + 1;
        for (j, other) in right.iter().enumerate() {
            let changed = previous[j] + usize::from(letter != other);
            current[j + 1] = changed.min(previous[j + 1] + 1).min(current[j] + 1);
            if i > 0 && j > 0 && *letter == right[j - 1] && left[i - 1] == *other {
                current[j + 1] = current[j + 1].min(before_previous[j - 1] + 1);
            }
        }
        std::mem::swap(&mut before_previous, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    Some(previous[right.len()]).filter(|distance| *distance <= most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn misspelled_names_find_the_closest_one() {
        let names = ["IsKeyPressed", "IsKeyDown", "IsKeyJustPressed", "Sqrt", "Min", "Max"];
        assert_eq!(closest("IsKeyPresed", names), Some("IsKeyPressed"));
        assert_eq!(closest("iskeydown", names), Some("IsKeyDown"));
        assert_eq!(closest("Sqtr", names), Some("Sqrt"));
        assert_eq!(closest("Mix", names), Some("Max"));
        assert_eq!(hint("IsKeyDwon", names), ", did you mean `IsKeyDown`?");
    }

    #[test]
    fn unrelated_names_find_nothing() {
        let names = ["IsKeyPressed", "Sqrt", "i"];
        assert_eq!(closest("DrawText", names), None);
        assert_eq!(closest("x", names), None);
        assert_eq!(closest("", names), None);
        assert_eq!(closest("Sqrt", names), None, "the name itself is not a suggestion");
        assert_eq!(hint("DrawText", names), "");
    }
}
