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

/// Sort elements in reading order: top-to-bottom, then left-to-right.
///
/// The sort key is the frame's top-left origin `(y, x)`, matching how
/// production keyboard-nav tools (e.g. neru) order hints. `sort_by` is stable,
/// so elements with identical origins keep their input order deterministically.
///
/// ponytail: (y,x) is a readability heuristic, not a hint-stability guarantee —
/// hints shift when elements appear/disappear or the page scrolls. The hotkey
/// flow must freeze hints after enumeration (snapshot model), not re-sort.
pub fn sort_by_position(elements: &mut [Element]) {
    elements.sort_by(|a, b| {
        a.frame.1
            .total_cmp(&b.frame.1)
            .then(a.frame.0.total_cmp(&b.frame.0))
    });
}

/// Drop elements whose frame fully contains another element's frame.
///
/// Nested actionable elements (a button inside a table row, a link inside a
/// clickable div) would otherwise each get a hint on the same spot. Keep the
/// innermost element and drop the containers. Strict containment (at least
/// one edge differs) so identical frames are both kept.
///
/// Known tradeoffs (geometric, not semantic — core has no role info):
/// - Identical frames both survive → two hints on the same spot. Rare in
///   native apps; both stay keyboard-reachable, just visually stacked.
/// - The outer element is always dropped, even when it has its own action
///   (e.g. a table row that selects vs a button inside it that deletes).
///   Acceptable for now; revisit if row/tab targeting matters.
///
/// O(n²) over the collected set — fine at the walker's 2000-element cap.
pub fn dedup_nested_frames(elements: &mut Vec<Element>) {
    let drop: Vec<bool> = elements
        .iter()
        .map(|a| elements.iter().any(|b| !std::ptr::eq(a, b) && contains(a, b)))
        .collect();
    let mut i = 0;
    elements.retain(|_| {
        let keep = !drop[i];
        i += 1;
        keep
    });
}

/// True if `outer`'s frame fully contains `inner`'s, with at least one edge
/// strictly inside (so identical frames are not "contained").
fn contains(outer: &Element, inner: &Element) -> bool {
    let (ox, oy, ow, oh) = outer.frame;
    let (ix, iy, iw, ih) = inner.frame;
    ox <= ix
        && oy <= iy
        && ox + ow >= ix + iw
        && oy + oh >= iy + ih
        && (ox < ix || oy < iy || ox + ow > ix + iw || oy + oh > iy + ih)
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

    fn positioned(id: &str, x: f64, y: f64) -> Element {
        Element {
            id: id.to_string(),
            frame: (x, y, 10.0, 10.0),
        }
    }

    #[test]
    fn sorts_top_to_bottom_then_left_to_right() {
        let mut elements = vec![
            positioned("bottom", 0.0, 100.0),
            positioned("right", 200.0, 0.0),
            positioned("top-left", 0.0, 0.0),
        ];
        sort_by_position(&mut elements);
        let ids: Vec<&str> = elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["top-left", "right", "bottom"]);
    }

    #[test]
    fn stable_for_identical_origins() {
        let mut elements = vec![
            positioned("first", 0.0, 0.0),
            positioned("second", 0.0, 0.0),
        ];
        sort_by_position(&mut elements);
        let ids: Vec<&str> = elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["first", "second"]);
    }

    fn framed(id: &str, x: f64, y: f64, w: f64, h: f64) -> Element {
        Element {
            id: id.to_string(),
            frame: (x, y, w, h),
        }
    }

    #[test]
    fn drops_contained_elements_keeps_innermost() {
        // container (0,0,100,100) contains button (10,10,20,20).
        let mut elements = vec![
            framed("container", 0.0, 0.0, 100.0, 100.0),
            framed("button", 10.0, 10.0, 20.0, 20.0),
        ];
        dedup_nested_frames(&mut elements);
        let ids: Vec<&str> = elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["button"]);
    }

    #[test]
    fn keeps_sibling_elements() {
        let mut elements = vec![
            framed("left", 0.0, 0.0, 10.0, 10.0),
            framed("right", 20.0, 0.0, 10.0, 10.0),
        ];
        dedup_nested_frames(&mut elements);
        let ids: Vec<&str> = elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["left", "right"]);
    }

    #[test]
    fn keeps_identical_frames() {
        // Strict containment: identical frames are not "contained".
        let mut elements = vec![
            framed("a", 0.0, 0.0, 10.0, 10.0),
            framed("b", 0.0, 0.0, 10.0, 10.0),
        ];
        dedup_nested_frames(&mut elements);
        let ids: Vec<&str> = elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b"]);
    }

    #[test]
    fn keeps_partial_overlap() {
        // Partial overlap is not containment — both kept.
        let mut elements = vec![
            framed("a", 0.0, 0.0, 10.0, 10.0),
            framed("b", 5.0, 5.0, 10.0, 10.0),
        ];
        dedup_nested_frames(&mut elements);
        let ids: Vec<&str> = elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b"]);
    }

    #[test]
    fn drops_multi_level_nested_frames() {
        // Transitive containment: outer > middle > inner. All-pairs scan must
        // drop both outer and middle, keeping only the innermost.
        let mut elements = vec![
            framed("outer", 0.0, 0.0, 100.0, 100.0),
            framed("middle", 10.0, 10.0, 80.0, 80.0),
            framed("inner", 20.0, 20.0, 20.0, 20.0),
        ];
        dedup_nested_frames(&mut elements);
        let ids: Vec<&str> = elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["inner"]);
    }
}
