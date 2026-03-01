use crate::puzzle::{Coord, Piece};
use crate::solver::rotations::unique_rotations;
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct BitPiece {
    pub piece_id: usize,
    pub placements: Vec<u64>,
    pub possible_by_cell: Vec<Vec<u64>>,
    pub placement_chunks: Vec<[u64; 8]>,
}

impl BitPiece {
    pub fn new(piece: Piece, dims: &Coord) -> Self {
        let mut dedup = HashSet::new();
        for rotated in unique_rotations(&piece) {
            for placement in generate_placements(&rotated, dims) {
                dedup.insert(placement);
            }
        }

        let mut placements: Vec<u64> = dedup.into_iter().collect();
        placements.sort_unstable();
        let possible_by_cell = build_possible(&placements, dims);
        let placement_chunks = build_chunks(&placements);
        BitPiece {
            piece_id: piece.piece_id,
            placements,
            possible_by_cell,
            placement_chunks,
        }
    }
}

pub fn generate_placements(piece: &Piece, dims: &Coord) -> Vec<u64> {
    let mut placements = Vec::new();
    let blocks = &piece.blocks;

    for x in 0..dims.x {
        for y in 0..dims.y {
            for z in 0..dims.z {
                let mut valid = true;
                let mut bits = 0u64;

                for block in blocks.iter() {
                    let coord = Coord::new(block.x + x, block.y + y, block.z + z);
                    if coord.in_bounds(dims) {
                        let index = coord.to_index(dims);
                        bits |= 1 << index;
                    } else {
                        valid = false;
                        break;
                    }
                }

                if valid {
                    placements.push(bits);
                }
            }
        }
    }
    placements
}

fn build_possible(placements: &[u64], dims: &Coord) -> Vec<Vec<u64>> {
    let total = (dims.x * dims.y * dims.z) as usize;
    let mut possible = vec![Vec::new(); total];

    for z in 0..dims.z {
        for y in 0..dims.y {
            for x in 0..dims.x {
                let index = Coord { x, y, z }.to_index(dims);
                let mask = 1u64 << index;
                let mut pos = Vec::new();
                for &p in placements {
                    if p & mask != 0 {
                        pos.push(p);
                    }
                }
                possible[index] = pos;
            }
        }
    }
    possible
}

fn build_chunks(placements: &[u64]) -> Vec<[u64; 8]> {
    let mut chunks = Vec::new();
    let mut i = 0;
    while i < placements.len() {
        let mut chunk = [0u64; 8];
        for j in 0..8 {
            if i + j < placements.len() {
                chunk[j] = placements[i + j];
            }
        }
        chunks.push(chunk);
        i += 8;
    }
    chunks
}

#[allow(dead_code)]
pub fn find_least_placements(bit_pieces: &[BitPiece], remaining: &[usize]) -> Option<usize> {
    let mut best_piece = None;
    let mut best_count = usize::MAX;

    for &piece_id in remaining {
        let piece = &bit_pieces[piece_id];
        let count: usize = piece.placements.len();
        if count < best_count {
            best_count = count;
            best_piece = Some(piece_id);
        }
    }

    best_piece
}
