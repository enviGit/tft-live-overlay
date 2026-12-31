//! Where the champions of the plan stand when an augment asks for something
//! special.

use serde_json::Value;

use crate::{guide::Spot, names::Names};

const COLUMNS: usize = 7;
const MIDDLE: usize = 3;

/// What an augment asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Exactly so many stand in the first row.
    Front(usize),
    /// The champion in the middle of the first row gets stronger.
    Center,
    /// Two and two, with nobody else next to them.
    Pairs,
}

impl Wish {
    pub fn of(data: &Value) -> Option<Self> {
        match data["kind"].as_str()? {
            "front" => Some(Self::Front(data["count"].as_u64()? as usize)),
            "center" => Some(Self::Center),
            "pairs" => Some(Self::Pairs),
            _ => None,
        }
    }
}

/// Row and column.
type Hex = [usize; 2];

/// The hex of each champion of a board.
pub fn arrange(spots: &[Spot], names: &Names, wishes: &[Wish]) -> Vec<Hex> {
    let mut hexes: Vec<Hex> = spots.iter().map(|spot| [spot.row, spot.col]).collect();
    // How much somebody belongs into the first row.
    let tough = |at: usize| {
        let spot = &spots[at];
        let cost = names.champions[spot.champion].cost;
        (names.toughness(spot.champion), spot.items.len(), cost)
    };
    for wish in wishes {
        match wish {
            Wish::Front(count) => front(&mut hexes, *count, tough),
            Wish::Center => center(&mut hexes, tough),
            Wish::Pairs => pairs(&mut hexes, tough),
        }
    }
    hexes
}

fn row(hexes: &[Hex], row: usize) -> Vec<usize> {
    (0..hexes.len()).filter(|at| hexes[*at][0] == row).collect()
}

/// Sends somebody to the closest free hex of a row.
fn send(hexes: &mut [Hex], at: usize, row: usize) {
    let from = hexes[at][1];
    let free = (0..COLUMNS).filter(|column| !hexes.contains(&[row, *column]));
    if let Some(column) = free.min_by_key(|column| column.abs_diff(from)) {
        hexes[at] = [row, column];
    }
}

fn front<K: Ord>(hexes: &mut [Hex], count: usize, tough: impl Fn(usize) -> K) {
    let mut first = row(hexes, 0);
    first.sort_by_key(|at| tough(*at));
    let spare = first.len().saturating_sub(count);
    for at in &first[..spare] {
        send(hexes, *at, 1);
    }
    let mut second = row(hexes, 1);
    second.sort_by_key(|at| tough(*at));
    let missing = count.saturating_sub(first.len());
    for at in second.iter().rev().take(missing) {
        send(hexes, *at, 0);
    }
}

fn center<K: Ord>(hexes: &mut [Hex], tough: impl Fn(usize) -> K) {
    let Some(best) = row(hexes, 0).into_iter().max_by_key(|at| tough(*at)) else {
        return;
    };
    let middle = [0, MIDDLE];
    if let Some(other) = hexes.iter().position(|hex| *hex == middle) {
        hexes[other] = hexes[best];
    }
    hexes[best] = middle;
}

/// The first and the last row are far enough from each other.
fn pairs<K: Ord>(hexes: &mut [Hex], tough: impl Fn(usize) -> K) {
    let of_two = |count: usize| -> Option<&[usize]> {
        Some(match count {
            0 => &[],
            1 => &[3],
            2 => &[3, 4],
            3 => &[1, 2, 5],
            4 => &[1, 2, 4, 5],
            5 => &[0, 1, 3, 4, 6],
            _ => return None,
        })
    };
    let ahead = |hexes: &[Hex], is_ahead: bool| -> Vec<usize> {
        let all = 0..hexes.len();
        all.filter(|at| (hexes[*at][0] < 2) == is_ahead).collect()
    };
    let groups = [(0, ahead(hexes, true)), (3, ahead(hexes, false))];
    // Too many for one row: better the guide than half of a plan.
    if groups
        .iter()
        .any(|(_, group)| of_two(group.len()).is_none())
    {
        return;
    }
    for (row, mut group) in groups {
        let columns = of_two(group.len()).unwrap_or_default();
        // The one without a partner gets nothing, so it is the least important.
        let alone = group.iter().copied().min_by_key(|at| tough(*at));
        let alone = alone.filter(|_| group.len() % 2 == 1);
        group.sort_by_key(|at| (Some(*at) == alone, hexes[*at][1]));
        for (at, column) in group.into_iter().zip(columns) {
            hexes[at] = [row, *column];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::Guide;

    /// Hexes that touch.
    fn is_next([row, column]: Hex, [other_row, other_column]: Hex) -> bool {
        // Every second row is half a hex to the right.
        let place = |row: usize, column: usize| 2 * column as i32 + (row % 2) as i32;
        let across = (place(row, column) - place(other_row, other_column)).abs();
        matches!((row.abs_diff(other_row), across), (0, 2) | (1, 1))
    }

    #[test]
    fn everybody_has_a_hex_of_their_own() {
        let names = Names::embedded();
        let all = [
            &[Wish::Front(2)][..],
            &[Wish::Center],
            &[Wish::Pairs],
            &[Wish::Pairs, Wish::Center],
        ];
        for comp in &Guide::embedded(&names).comps {
            let usual = arrange(&comp.board, &names, &[]);
            let guide: Vec<Hex> = comp.board.iter().map(|spot| [spot.row, spot.col]).collect();
            assert_eq!(usual, guide);
            for wishes in all {
                let hexes = arrange(&comp.board, &names, wishes);
                let mut single = hexes.clone();
                single.sort_unstable();
                single.dedup();
                assert_eq!(single.len(), comp.board.len(), "{} {wishes:?}", comp.name);
                assert!(
                    hexes
                        .iter()
                        .all(|[row, column]| *row < 4 && *column < COLUMNS)
                );
            }
        }
    }

    #[test]
    fn two_tanks_guard_the_front() {
        let names = Names::embedded();
        for comp in &Guide::embedded(&names).comps {
            let hexes = arrange(&comp.board, &names, &[Wish::Front(2)]);
            let first = row(&hexes, 0);
            assert_eq!(first.len(), 2, "{}", comp.name);
            let least = first
                .iter()
                .map(|at| names.toughness(comp.board[*at].champion));
            let sent = (0..hexes.len()).filter(|at| comp.board[*at].row == 0 && hexes[*at][0] != 0);
            let most = sent
                .map(|at| names.toughness(comp.board[at].champion))
                .max();
            assert!(most <= least.min(), "{}", comp.name);
        }
    }

    #[test]
    fn pairs_stand_alone() {
        let names = Names::embedded();
        let mut arranged = 0;
        for comp in &Guide::embedded(&names).comps {
            let ahead = comp.board.iter().filter(|spot| spot.row < 2).count();
            if ahead > 5 || comp.board.len() - ahead > 5 {
                continue;
            }
            arranged += 1;
            let hexes = arrange(&comp.board, &names, &[Wish::Pairs]);
            let near = |hex: &Hex| hexes.iter().filter(|other| is_next(*hex, **other)).count();
            let single = hexes.iter().filter(|hex| near(hex) == 0).count();
            assert!(hexes.iter().all(|hex| near(hex) < 2), "{}", comp.name);
            assert_eq!(single, ahead % 2 + (comp.board.len() - ahead) % 2);
        }
        assert!(arranged > 2);
    }
}
