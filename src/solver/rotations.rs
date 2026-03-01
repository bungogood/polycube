use crate::puzzle::{Coord, Piece};
use std::collections::HashSet;

fn permutations() -> [[usize; 3]; 6] {
    [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ]
}

fn parity(perm: [usize; 3]) -> i32 {
    let mut inv = 0;
    for i in 0..3 {
        for j in (i + 1)..3 {
            if perm[i] > perm[j] {
                inv += 1;
            }
        }
    }
    if inv % 2 == 0 {
        1
    } else {
        -1
    }
}

fn transform(block: Coord, perm: [usize; 3], signs: [i32; 3]) -> Coord {
    let vals = [block.x, block.y, block.z];
    Coord::new(
        signs[0] * vals[perm[0]],
        signs[1] * vals[perm[1]],
        signs[2] * vals[perm[2]],
    )
}

fn canonical_blocks(blocks: &[Coord]) -> Vec<(i32, i32, i32)> {
    let min_x = blocks.iter().map(|b| b.x).min().unwrap_or(0);
    let min_y = blocks.iter().map(|b| b.y).min().unwrap_or(0);
    let min_z = blocks.iter().map(|b| b.z).min().unwrap_or(0);

    let mut key: Vec<(i32, i32, i32)> = blocks
        .iter()
        .map(|b| (b.x - min_x, b.y - min_y, b.z - min_z))
        .collect();
    key.sort_unstable();
    key
}

pub fn unique_rotations(piece: &Piece) -> Vec<Piece> {
    let mut seen: HashSet<Vec<(i32, i32, i32)>> = HashSet::new();
    let mut result = Vec::new();

    for perm in permutations() {
        let perm_parity = parity(perm);
        for sx in [-1, 1] {
            for sy in [-1, 1] {
                for sz in [-1, 1] {
                    let det = perm_parity * sx * sy * sz;
                    if det != 1 {
                        continue;
                    }

                    let rotated_blocks: Vec<Coord> = piece
                        .blocks
                        .iter()
                        .map(|&b| transform(b, perm, [sx, sy, sz]))
                        .collect();

                    let key = canonical_blocks(&rotated_blocks);
                    if !seen.insert(key) {
                        continue;
                    }

                    let normalized = Piece {
                        name: piece.name.clone(),
                        piece_id: piece.piece_id,
                        color: piece.color,
                        blocks: rotated_blocks,
                    }
                    .normalise();

                    result.push(normalized);
                }
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::puzzle::Color;

    #[test]
    fn test_rotation_count() {
        let piece = Piece {
            name: "test".to_string(),
            piece_id: 0,
            color: Color::Red,
            blocks: vec![
                Coord::new(0, 0, 0),
                Coord::new(1, 0, 0),
                Coord::new(0, 1, 0),
                Coord::new(0, 0, 1),
                Coord::new(1, 1, 0),
            ],
        };
        let rots = unique_rotations(&piece);
        assert_eq!(rots.len(), 24);
    }
}
