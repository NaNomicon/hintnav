//! Platform-agnostic core for hintnav.
//!
//! Assigns keyboard hints to on-screen elements. The first `N` elements get
//! single-letter hints; the rest get multi-letter chains (`aa`, `ab`, ...).

/// An on-screen element that can receive a keyboard hint.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// Stable identifier for the element.
    pub id: String,
    /// Screen frame in points: (x, y, width, height).
    pub frame: (f64, f64, f64, f64),
}

/// Assign a keyboard hint to every element.
///
/// The first `single_letter_count` elements receive single-letter hints
/// (`a`, `b`, ...). Remaining elements receive two-letter chains (`aa`,
/// `ab`, ...). Hints are assigned in the order the elements are given.
///
/// Returns `None` if there are more elements than the hint alphabet can
/// cover (single letters plus all two-letter chains).
pub fn assign_hints(
    elements: &[Element],
    single_letter_count: usize,
) -> Option<Vec<String>> {
    const ALPHABET: &[char] = &[
        'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n',
        'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z',
    ];

    let single_letter_count = single_letter_count.min(ALPHABET.len());
    let chain_capacity = ALPHABET.len() * ALPHABET.len();
    let total_capacity = single_letter_count + chain_capacity;

    if elements.len() > total_capacity {
        return None;
    }

    let mut hints = Vec::with_capacity(elements.len());

    for (i, _) in elements.iter().enumerate() {
        if i < single_letter_count {
            hints.push(ALPHABET[i].to_string());
        } else {
            let n = i - single_letter_count;
            let first = ALPHABET[n / ALPHABET.len()];
            let second = ALPHABET[n % ALPHABET.len()];
            hints.push(format!("{first}{second}"));
        }
    }

    Some(hints)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(id: &str) -> Element {
        Element {
            id: id.to_string(),
            frame: (0.0, 0.0, 10.0, 10.0),
        }
    }

    #[test]
    fn single_letters_first() {
        let elements = vec![element("a"), element("b"), element("c")];
        let hints = assign_hints(&elements, 2).unwrap();
        assert_eq!(hints, vec!["a", "b", "aa"]);
    }

    #[test]
    fn chains_after_single_letters() {
        let elements = vec![element("a"), element("b"), element("c"), element("d")];
        let hints = assign_hints(&elements, 1).unwrap();
        assert_eq!(hints, vec!["a", "aa", "ab", "ac"]);
    }

    #[test]
    fn all_single_letters() {
        let elements: Vec<Element> = (0..26).map(|i| element(&i.to_string())).collect();
        let hints = assign_hints(&elements, 26).unwrap();
        assert_eq!(hints[0], "a");
        assert_eq!(hints[25], "z");
    }

    #[test]
    fn too_many_elements_returns_none() {
        // 26 single + 26*26 chains = 702 capacity; 703 overflows.
        let elements: Vec<Element> = (0..703).map(|i| element(&i.to_string())).collect();
        assert!(assign_hints(&elements, 26).is_none());
    }
}
