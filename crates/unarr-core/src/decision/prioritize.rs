//! What Sonarr's and Radarr's `DownloadDecisionPriorizationService` share:
//! the decisions grouped by series or movie, each group best first.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::model::Protocol;

/// `PrioritizeDecisions`: the items with a group (a series or a movie id)
/// grouped in order of first appearance, as `GroupBy` does, each group
/// sorted best first by `compare` (greater is better); the items without a
/// group last, in the order they came (`Union`).
///
/// Each item is tagged with its group, and a stable sort by the tag alone
/// gives each group its items in the order they came; each group is then
/// sorted on its own, as the original does (`OrderByDescending` is stable:
/// ties keep their order). Sorted in place, so the items move instead of
/// being copied. One sort over the whole batch by group then `compare`
/// would not do: `compare` is a total order within a group only (Sonarr's
/// `CompareEpisodeCount` ranks episode counts one way for two anime and the
/// other way otherwise, so across series it can make a cycle).
pub fn by_group<T>(
    items: Vec<T>,
    group: impl Fn(&T) -> Option<i64>,
    mut compare: impl FnMut(&T, &T) -> Ordering,
) -> Vec<T> {
    let mut groups: HashMap<i64, usize> = HashMap::new();
    let mut tagged: Vec<(usize, T)> = items
        .into_iter()
        .map(|item| {
            let tag = match group(&item) {
                Some(id) => {
                    let next = groups.len();
                    *groups.entry(id).or_insert(next)
                }
                None => usize::MAX,
            };
            (tag, item)
        })
        .collect();
    tagged.sort_by_key(|(tag, _)| *tag);
    for run in tagged.chunk_by_mut(|(a, _), (b, _)| a == b) {
        if run[0].0 != usize::MAX {
            run.sort_by(|(_, a), (_, b)| compare(b, a));
        }
    }
    tagged.into_iter().map(|(_, item)| item).collect()
}

/// Unarr's own step of `DownloadDecisionComparer`, just before
/// `ComparePeersIfTorrent`: two releases of different protocols that are
/// still tied, usenet first, then torrent, then an unknown protocol.
///
/// Without it the comparer is not a total order: `ComparePeersIfTorrent`
/// and `CompareAgeIfUsenet` call two releases of different protocols
/// equal, so they fall through to `CompareSize`, and torrent A (1,000
/// seeders, 1 GB), torrent B (10 seeders, 3 GB) and usenet C (2 GB) make a
/// cycle, A > B > C > A. .NET's sort then gives an arbitrary order; Rust's
/// may panic. A torrent and a usenet release get this far only when the
/// delay profile prefers neither protocol (`preferredProtocol` missing or
/// unknown: the API stores it as `Unknown`, as the original does, and
/// refuses it no more than the original); a release of unknown protocol,
/// whenever the preferred protocol is not its own. The original's order
/// is undefined there. Usenet goes first as the default delay profile
/// prefers it. Releases of one protocol are ordered as before, and with a
/// profile preferring usenet or torrent the step changes nothing for
/// those two.
pub fn compare_protocols_still_tied(x: Protocol, y: Protocol) -> Ordering {
    let rank = |p: Protocol| match p {
        Protocol::Usenet => 2,
        Protocol::Torrent => 1,
        Protocol::Unknown => 0,
    };
    rank(x).cmp(&rank(y))
}

/// Panics unless `compare` is a total order on `items` (a total preorder:
/// ties allowed): antisymmetric, and transitive for both `<=` and `<`.
#[cfg(test)]
pub fn assert_total_order<T>(
    items: &[T],
    compare: impl Fn(&T, &T) -> Ordering,
    label: impl Fn(&T) -> String,
) {
    for a in items {
        for b in items {
            let ab = compare(a, b);
            assert_eq!(
                ab,
                compare(b, a).reverse(),
                "not antisymmetric: {} vs {}",
                label(a),
                label(b)
            );
            if ab == Ordering::Greater {
                continue;
            }
            for c in items {
                let bc = compare(b, c);
                if bc == Ordering::Greater {
                    continue;
                }
                let ac = compare(a, c);
                let strict = ab == Ordering::Less || bc == Ordering::Less;
                let expected = if strict { Ordering::Less } else { Ordering::Equal };
                assert_eq!(
                    ac,
                    expected,
                    "not transitive: {} {:?} {} {:?} {}",
                    label(a),
                    ab,
                    label(b),
                    bc,
                    label(c)
                );
            }
        }
    }
}

/// A small deterministic generator for the property tests: xorshift.
#[cfg(test)]
pub struct Rng(pub u64);

#[cfg(test)]
impl Rng {
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_keep_their_first_appearance_and_the_ungrouped_go_last() {
        // (group, score, name)
        let items = vec![
            (Some(2), 1, "b1"),
            (None, 9, "x"),
            (Some(1), 1, "a1"),
            (Some(2), 3, "b3"),
            (None, 0, "y"),
            (Some(1), 2, "a2"),
            (Some(2), 1, "b1-tie"),
        ];
        let ranked = by_group(items, |i| i.0, |x, y| x.1.cmp(&y.1));
        let names: Vec<_> = ranked.iter().map(|i| i.2).collect();
        // Best first, ties in the order they came, the ungrouped unsorted.
        assert_eq!(names, ["b3", "b1", "b1-tie", "a2", "a1", "x", "y"]);
    }

    #[test]
    fn protocols_still_tied_put_usenet_first() {
        use Protocol::{Torrent, Unknown, Usenet};
        assert_eq!(compare_protocols_still_tied(Torrent, Unknown), Ordering::Greater);
        assert_eq!(compare_protocols_still_tied(Unknown, Usenet), Ordering::Less);
        assert_eq!(compare_protocols_still_tied(Usenet, Torrent), Ordering::Greater);
        assert_eq!(compare_protocols_still_tied(Torrent, Usenet), Ordering::Less);
        assert_eq!(compare_protocols_still_tied(Torrent, Torrent), Ordering::Equal);
        assert_eq!(compare_protocols_still_tied(Usenet, Usenet), Ordering::Equal);
    }

    #[test]
    #[should_panic(expected = "not transitive")]
    fn the_checker_finds_a_cycle() {
        // Rock, paper, scissors.
        let beats = |x: &u8, y: &u8| match (x, y) {
            _ if x == y => Ordering::Equal,
            (0, 2) | (1, 0) | (2, 1) => Ordering::Greater,
            _ => Ordering::Less,
        };
        assert_total_order(&[0u8, 1, 2], beats, |x| x.to_string());
    }
}
