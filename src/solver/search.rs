use crate::puzzle::{Coord, Puzzle};
use crate::solver::placements::BitPiece;
use crate::solver::{CubeSolver, Solution};
use rayon::prelude::*;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[cfg(feature = "portable-simd")]
use std::simd::cmp::SimdPartialEq;
#[cfg(feature = "portable-simd")]
use std::simd::num::SimdUint;
#[cfg(feature = "portable-simd")]
use std::simd::u64x8;

const MAX_PIECES: usize = 32;

#[derive(Clone, Copy)]
enum CellChoice {
    FirstFree,
    Mch,
    Hybrid(usize),
}

#[derive(Clone)]
struct SearchData {
    puzzle: Puzzle,
    bit_pieces: Vec<BitPiece>,
    full_mask: u64,
    black_mask: u64,
}

impl SearchData {
    fn new(puzzle: Puzzle) -> Self {
        let dims = puzzle.dims();
        let total = (dims.x * dims.y * dims.z) as usize;
        let full_mask = if total == 64 {
            u64::MAX
        } else {
            (1u64 << total) - 1
        };

        let bit_pieces = puzzle
            .pieces
            .iter()
            .map(|p| BitPiece::new(p.clone(), &dims))
            .collect();

        let mut black_mask = 0u64;
        for z in 0..dims.z {
            for y in 0..dims.y {
                for x in 0..dims.x {
                    if (x + y + z) % 2 == 0 {
                        let idx = Coord::new(x, y, z).to_index(&dims);
                        black_mask |= 1u64 << idx;
                    }
                }
            }
        }

        Self {
            puzzle,
            bit_pieces,
            full_mask,
            black_mask,
        }
    }

    fn piece_count(&self) -> usize {
        self.bit_pieces.len()
    }

    fn placements_count(&self, piece_id: usize) -> usize {
        self.bit_pieces[piece_id].placements.len()
    }

    fn show_solution(&self, solution: &[(usize, u64)]) {
        let occupied: u64 = solution.iter().map(|(_, b)| b).fold(0, |a, b| a | b);
        self.puzzle.show(occupied, solution);
    }

    fn new_cube(&self, occupied: u64, prev: usize) -> Option<(usize, u64)> {
        let total = self.puzzle.total_cells();
        let mut cube = prev;
        while cube < total {
            let mask = 1u64 << cube;
            if occupied & mask == 0 {
                return Some((cube, mask));
            }
            cube += 1;
        }
        None
    }

    fn most_constrained_cube(&self, occupied: u64, remaining_mask: u32) -> Option<(usize, u64)> {
        let total = self.puzzle.total_cells();
        let mut best: Option<(usize, usize)> = None;

        for cube in 0..total {
            let mask = 1u64 << cube;
            if occupied & mask != 0 {
                continue;
            }

            let count = self.number_orientations_for_coord(occupied, remaining_mask, cube);
            if count == 0 {
                return None;
            }

            match best {
                None => best = Some((cube, count)),
                Some((_, best_count)) if count < best_count => best = Some((cube, count)),
                _ => {}
            }
        }

        best.map(|(cube, _)| (cube, 1u64 << cube))
    }

    fn parity_possible(&self, occupied: u64, remaining_mask: u32) -> bool {
        let empty_black = ((self.black_mask & !occupied) & self.full_mask).count_ones() as usize;

        let mut dp: u128 = 1;
        let mut mask = remaining_mask;

        while mask != 0 {
            let pid = mask.trailing_zeros() as usize;
            mask &= mask - 1;

            let mut options: u128 = 0;
            let mut any_fit = false;

            for &placement in &self.bit_pieces[pid].placements {
                if placement & occupied != 0 {
                    continue;
                }
                any_fit = true;
                let black = (placement & self.black_mask).count_ones() as usize;
                options |= 1u128 << black;
            }

            if !any_fit {
                return false;
            }

            let mut next: u128 = 0;
            let mut obits = options;
            while obits != 0 {
                let shift = obits.trailing_zeros() as usize;
                obits &= obits - 1;
                next |= dp << shift;
            }
            dp = next;
        }

        ((dp >> empty_black) & 1) == 1
    }

    fn can_pieces_fit(&self, occupied: u64, remaining_mask: u32) -> bool {
        let mut mask = remaining_mask;
        while mask != 0 {
            let pid = mask.trailing_zeros() as usize;
            mask &= mask - 1;

            let mut fits = false;
            for &placement in &self.bit_pieces[pid].placements {
                if placement & occupied == 0 {
                    fits = true;
                    break;
                }
            }

            if !fits {
                return false;
            }
        }
        true
    }

    #[cfg(feature = "portable-simd")]
    fn has_full_coverage_simd(&self, occupied: u64, remaining_mask: u32) -> bool {
        let mut coverage = occupied;
        let occ = u64x8::splat(occupied);
        let zero = u64x8::splat(0);

        let mut mask = remaining_mask;
        while mask != 0 {
            let pid = mask.trailing_zeros() as usize;
            mask &= mask - 1;

            for chunk in &self.bit_pieces[pid].placement_chunks {
                let v = u64x8::from_array(*chunk);
                let intersects = v & occ;
                let valid = intersects.simd_eq(zero);
                let placed = valid.select(v, zero);
                coverage |= placed.reduce_or();
            }

            if coverage == self.full_mask {
                return true;
            }
        }

        coverage == self.full_mask
    }

    #[cfg(not(feature = "portable-simd"))]
    fn has_full_coverage_simd(&self, occupied: u64, remaining_mask: u32) -> bool {
        let mut coverage = occupied;

        let mut mask = remaining_mask;
        while mask != 0 {
            let pid = mask.trailing_zeros() as usize;
            mask &= mask - 1;

            for chunk in &self.bit_pieces[pid].placement_chunks {
                let p0 = chunk[0];
                if p0 != 0 && p0 & occupied == 0 {
                    coverage |= p0;
                }
                let p1 = chunk[1];
                if p1 != 0 && p1 & occupied == 0 {
                    coverage |= p1;
                }
                let p2 = chunk[2];
                if p2 != 0 && p2 & occupied == 0 {
                    coverage |= p2;
                }
                let p3 = chunk[3];
                if p3 != 0 && p3 & occupied == 0 {
                    coverage |= p3;
                }
                let p4 = chunk[4];
                if p4 != 0 && p4 & occupied == 0 {
                    coverage |= p4;
                }
                let p5 = chunk[5];
                if p5 != 0 && p5 & occupied == 0 {
                    coverage |= p5;
                }
                let p6 = chunk[6];
                if p6 != 0 && p6 & occupied == 0 {
                    coverage |= p6;
                }
                let p7 = chunk[7];
                if p7 != 0 && p7 & occupied == 0 {
                    coverage |= p7;
                }
            }

            if coverage == self.full_mask {
                return true;
            }
        }

        coverage == self.full_mask
    }

    fn number_orientations_for_coord(
        &self,
        occupied: u64,
        remaining_mask: u32,
        coord_idx: usize,
    ) -> usize {
        let cell_mask = 1u64 << coord_idx;
        let mut total = 0usize;
        let mut mask = remaining_mask;
        while mask != 0 {
            let pid = mask.trailing_zeros() as usize;
            mask &= mask - 1;

            total += self.bit_pieces[pid]
                .placements
                .iter()
                .filter(|&&p| p & occupied == 0)
                .filter(|&&p| p & cell_mask != 0)
                .count();
        }
        total
    }

    fn constrain_start(&self) -> (usize, Vec<u64>) {
        let constrained = self
            .bit_pieces
            .iter()
            .min_by_key(|p| p.placements.len())
            .map(|p| p.piece_id)
            .unwrap_or(0);

        let dims = self.puzzle.dims();
        let mut seen = HashSet::new();
        let mut unique_starts = Vec::new();

        let all_mask = if self.piece_count() == 32 {
            u32::MAX
        } else {
            (1u32 << self.piece_count()) - 1
        };
        let remaining_mask = all_mask & !(1u32 << constrained);

        for &placement in &self.bit_pieces[constrained].placements {
            let rots = Self::all_cube_rotations(placement, dims);
            if rots.iter().any(|r| seen.contains(r)) {
                continue;
            }

            for r in &rots {
                seen.insert(*r);
            }

            let mut best = placement;
            let mut best_score = usize::MAX;
            for r in rots {
                let score = self.number_orientations_for_coord(r, remaining_mask, 0);
                if score < best_score {
                    best_score = score;
                    best = r;
                }
            }

            unique_starts.push(best);
        }

        (constrained, unique_starts)
    }

    fn all_cube_rotations(bits: u64, dims: Coord) -> Vec<u64> {
        let coords = Self::coords_from_bits(bits, dims);
        let perms = [
            [0usize, 1usize, 2usize],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];

        let mut out = HashSet::new();
        for perm in perms {
            let perm_parity = Self::perm_parity(perm);
            for sx in [-1i32, 1i32] {
                for sy in [-1i32, 1i32] {
                    for sz in [-1i32, 1i32] {
                        if perm_parity * sx * sy * sz != 1 {
                            continue;
                        }

                        let mut rotated = 0u64;
                        for c in &coords {
                            let vals = [c.x, c.y, c.z];
                            let signs = [sx, sy, sz];
                            let ds = [dims.x - 1, dims.y - 1, dims.z - 1];

                            let mut out_vals = [0i32; 3];
                            for i in 0..3 {
                                let src = vals[perm[i]];
                                out_vals[i] = if signs[i] == 1 { src } else { ds[i] - src };
                            }

                            let idx =
                                Coord::new(out_vals[0], out_vals[1], out_vals[2]).to_index(&dims);
                            rotated |= 1u64 << idx;
                        }

                        out.insert(rotated);
                    }
                }
            }
        }

        out.into_iter().collect()
    }

    fn perm_parity(perm: [usize; 3]) -> i32 {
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

    fn coords_from_bits(bits: u64, dims: Coord) -> Vec<Coord> {
        let mut out = Vec::new();
        for z in 0..dims.z {
            for y in 0..dims.y {
                for x in 0..dims.x {
                    let idx = Coord::new(x, y, z).to_index(&dims);
                    if bits & (1u64 << idx) != 0 {
                        out.push(Coord::new(x, y, z));
                    }
                }
            }
        }
        out
    }

    fn ordered_pieces_for_cell(
        &self,
        cube: usize,
        remaining_mask: u32,
    ) -> ([usize; MAX_PIECES], usize) {
        let mut ids = [usize::MAX; MAX_PIECES];
        let mut counts = [usize::MAX; MAX_PIECES];
        let mut len = 0usize;

        let mut mask = remaining_mask;
        while mask != 0 {
            let pid = mask.trailing_zeros() as usize;
            mask &= mask - 1;

            let cnt = self.bit_pieces[pid].possible_by_cell[cube].len();
            if cnt == 0 {
                continue;
            }

            let mut pos = len;
            while pos > 0 && cnt < counts[pos - 1] {
                ids[pos] = ids[pos - 1];
                counts[pos] = counts[pos - 1];
                pos -= 1;
            }
            ids[pos] = pid;
            counts[pos] = cnt;
            len += 1;
        }

        (ids, len)
    }
}

pub struct BaselineSolver {
    data: SearchData,
    solutions: Vec<Solution>,
    nodes_visited: usize,
}

impl BaselineSolver {
    pub fn new(puzzle: Puzzle) -> Self {
        Self {
            data: SearchData::new(puzzle),
            solutions: Vec::new(),
            nodes_visited: 0,
        }
    }

    fn solve_board(
        &self,
        occupied: u64,
        prev: usize,
        remaining_mask: u32,
        placed: &mut Solution,
        max_solutions: usize,
        nodes: &mut usize,
        out: &mut Vec<Solution>,
    ) {
        *nodes += 1;

        if out.len() >= max_solutions {
            return;
        }
        if remaining_mask == 0 {
            out.push(placed.clone());
            return;
        }

        let (cube, mask) = match self.data.new_cube(occupied, prev) {
            Some(v) => v,
            None => return,
        };

        let mut bits = remaining_mask;
        while bits != 0 {
            let pid = bits.trailing_zeros() as usize;
            bits &= bits - 1;

            for &placement in &self.data.bit_pieces[pid].possible_by_cell[cube] {
                if placement & occupied != 0 || placement & mask == 0 {
                    continue;
                }

                let new_occupied = occupied | placement;
                let next_remaining = remaining_mask & !(1u32 << pid);

                placed.push((pid, placement));
                self.solve_board(
                    new_occupied,
                    cube,
                    next_remaining,
                    placed,
                    max_solutions,
                    nodes,
                    out,
                );
                placed.pop();

                if out.len() >= max_solutions {
                    return;
                }
            }
        }
    }
}

impl CubeSolver for BaselineSolver {
    fn piece_count(&self) -> usize {
        self.data.piece_count()
    }

    fn placements_count(&self, piece_id: usize) -> usize {
        self.data.placements_count(piece_id)
    }

    fn nodes_visited(&self) -> usize {
        self.nodes_visited
    }

    fn solve(&mut self, max_solutions: usize) -> Vec<Solution> {
        let mut solutions = Vec::new();
        let mut nodes_visited = 0usize;

        let all_mask = if self.data.piece_count() == 32 {
            u32::MAX
        } else {
            (1u32 << self.data.piece_count()) - 1
        };

        let mut starts = self.data.bit_pieces[0].placements.clone();
        if starts.is_empty() {
            starts.push(0);
        }

        for start in starts {
            let mut placed = vec![(0usize, start)];
            let remaining_mask = all_mask & !(1u32 << 0);
            self.solve_board(
                start,
                0,
                remaining_mask,
                &mut placed,
                max_solutions,
                &mut nodes_visited,
                &mut solutions,
            );
            if solutions.len() >= max_solutions {
                break;
            }
        }

        self.nodes_visited = nodes_visited;
        self.solutions = solutions;
        self.solutions.clone()
    }

    fn show_solution(&self, solution: &[(usize, u64)]) {
        self.data.show_solution(solution);
    }
}

pub struct Solver {
    data: SearchData,
    use_parity: bool,
    solutions: Vec<Solution>,
    nodes_visited: usize,
}

impl Solver {
    pub fn new(puzzle: Puzzle) -> Self {
        Self::new_with_parity(puzzle, false)
    }

    pub fn new_with_parity(puzzle: Puzzle, use_parity: bool) -> Self {
        Self {
            data: SearchData::new(puzzle),
            use_parity,
            solutions: Vec::new(),
            nodes_visited: 0,
        }
    }

    fn solve_board(
        &self,
        occupied: u64,
        prev: usize,
        remaining_mask: u32,
        placed: &mut Solution,
        max_solutions: usize,
        nodes: &mut usize,
        out: &mut Vec<Solution>,
    ) {
        *nodes += 1;

        if out.len() >= max_solutions {
            return;
        }
        if remaining_mask == 0 {
            out.push(placed.clone());
            return;
        }

        let (cube, mask) = match self.data.new_cube(occupied, prev) {
            Some(v) => v,
            None => return,
        };

        let (ordered, ordered_len) = self.data.ordered_pieces_for_cell(cube, remaining_mask);
        if ordered_len == 0 {
            return;
        }

        for &pid in ordered.iter().take(ordered_len) {
            let placements = &self.data.bit_pieces[pid].possible_by_cell[cube];

            for &placement in placements {
                if placement & occupied != 0 || placement & mask == 0 {
                    continue;
                }

                let new_occupied = occupied | placement;
                let next_remaining = remaining_mask & !(1u32 << pid);

                if !self.data.can_pieces_fit(new_occupied, next_remaining) {
                    continue;
                }
                if self.use_parity && !self.data.parity_possible(new_occupied, next_remaining) {
                    continue;
                }
                if !self
                    .data
                    .has_full_coverage_simd(new_occupied, next_remaining)
                {
                    continue;
                }

                placed.push((pid, placement));
                self.solve_board(
                    new_occupied,
                    cube,
                    next_remaining,
                    placed,
                    max_solutions,
                    nodes,
                    out,
                );
                placed.pop();

                if out.len() >= max_solutions {
                    return;
                }
            }
        }
    }
}

impl CubeSolver for Solver {
    fn piece_count(&self) -> usize {
        self.data.piece_count()
    }

    fn placements_count(&self, piece_id: usize) -> usize {
        self.data.placements_count(piece_id)
    }

    fn nodes_visited(&self) -> usize {
        self.nodes_visited
    }

    fn solve(&mut self, max_solutions: usize) -> Vec<Solution> {
        let mut solutions = Vec::new();
        let mut nodes_visited = 0usize;

        let (fixed_piece, starts) = self.data.constrain_start();
        let all_mask = if self.data.piece_count() == 32 {
            u32::MAX
        } else {
            (1u32 << self.data.piece_count()) - 1
        };
        let remaining_mask = all_mask & !(1u32 << fixed_piece);

        for start in starts {
            let mut placed = vec![(fixed_piece, start)];
            self.solve_board(
                start,
                0,
                remaining_mask,
                &mut placed,
                max_solutions,
                &mut nodes_visited,
                &mut solutions,
            );
            if solutions.len() >= max_solutions {
                break;
            }
        }

        self.nodes_visited = nodes_visited;
        self.solutions = solutions;
        self.solutions.clone()
    }

    fn show_solution(&self, solution: &[(usize, u64)]) {
        self.data.show_solution(solution);
    }
}

pub struct MchSolver {
    data: SearchData,
    use_parity: bool,
    solutions: Vec<Solution>,
    nodes_visited: usize,
}

impl MchSolver {
    pub fn new(puzzle: Puzzle) -> Self {
        Self::new_with_parity(puzzle, false)
    }

    pub fn new_with_parity(puzzle: Puzzle, use_parity: bool) -> Self {
        Self {
            data: SearchData::new(puzzle),
            use_parity,
            solutions: Vec::new(),
            nodes_visited: 0,
        }
    }

    fn solve_board(
        &self,
        occupied: u64,
        remaining_mask: u32,
        placed: &mut Solution,
        max_solutions: usize,
        nodes: &mut usize,
        out: &mut Vec<Solution>,
    ) {
        *nodes += 1;

        if out.len() >= max_solutions {
            return;
        }
        if remaining_mask == 0 {
            out.push(placed.clone());
            return;
        }

        let (cube, mask) = match self.data.most_constrained_cube(occupied, remaining_mask) {
            Some(v) => v,
            None => return,
        };

        let (ordered, ordered_len) = self.data.ordered_pieces_for_cell(cube, remaining_mask);
        if ordered_len == 0 {
            return;
        }

        for &pid in ordered.iter().take(ordered_len) {
            let placements = &self.data.bit_pieces[pid].possible_by_cell[cube];
            for &placement in placements {
                if placement & occupied != 0 || placement & mask == 0 {
                    continue;
                }

                let new_occupied = occupied | placement;
                let next_remaining = remaining_mask & !(1u32 << pid);

                if !self.data.can_pieces_fit(new_occupied, next_remaining) {
                    continue;
                }
                if self.use_parity && !self.data.parity_possible(new_occupied, next_remaining) {
                    continue;
                }
                if !self
                    .data
                    .has_full_coverage_simd(new_occupied, next_remaining)
                {
                    continue;
                }

                placed.push((pid, placement));
                self.solve_board(
                    new_occupied,
                    next_remaining,
                    placed,
                    max_solutions,
                    nodes,
                    out,
                );
                placed.pop();

                if out.len() >= max_solutions {
                    return;
                }
            }
        }
    }
}

impl CubeSolver for MchSolver {
    fn piece_count(&self) -> usize {
        self.data.piece_count()
    }

    fn placements_count(&self, piece_id: usize) -> usize {
        self.data.placements_count(piece_id)
    }

    fn nodes_visited(&self) -> usize {
        self.nodes_visited
    }

    fn solve(&mut self, max_solutions: usize) -> Vec<Solution> {
        let mut solutions = Vec::new();
        let mut nodes_visited = 0usize;

        let (fixed_piece, starts) = self.data.constrain_start();
        let all_mask = if self.data.piece_count() == 32 {
            u32::MAX
        } else {
            (1u32 << self.data.piece_count()) - 1
        };
        let remaining_mask = all_mask & !(1u32 << fixed_piece);

        for start in starts {
            let mut placed = vec![(fixed_piece, start)];
            self.solve_board(
                start,
                remaining_mask,
                &mut placed,
                max_solutions,
                &mut nodes_visited,
                &mut solutions,
            );
            if solutions.len() >= max_solutions {
                break;
            }
        }

        self.nodes_visited = nodes_visited;
        self.solutions = solutions;
        self.solutions.clone()
    }

    fn show_solution(&self, solution: &[(usize, u64)]) {
        self.data.show_solution(solution);
    }
}

#[derive(Clone)]
struct FrontierState {
    occupied: u64,
    prev: usize,
    remaining_mask: u32,
    placed: Solution,
}

pub struct RayonSolver {
    data: SearchData,
    threads: Option<usize>,
    split_depth: usize,
    cell_choice: CellChoice,
    use_parity: bool,
    solutions: Vec<Solution>,
    nodes_visited: usize,
}

impl RayonSolver {
    pub fn new(puzzle: Puzzle, threads: Option<usize>) -> Self {
        Self::new_with_choice(puzzle, threads, 2, CellChoice::FirstFree, false)
    }

    pub fn new_mch(puzzle: Puzzle, threads: Option<usize>) -> Self {
        Self::new_with_choice(puzzle, threads, 2, CellChoice::Mch, false)
    }

    pub fn new_with_split_depth(
        puzzle: Puzzle,
        threads: Option<usize>,
        split_depth: usize,
        use_mch: bool,
        use_parity: bool,
    ) -> Self {
        let choice = if use_mch {
            CellChoice::Mch
        } else {
            CellChoice::FirstFree
        };
        Self::new_with_choice(puzzle, threads, split_depth, choice, use_parity)
    }

    fn new_with_choice(
        puzzle: Puzzle,
        threads: Option<usize>,
        split_depth: usize,
        cell_choice: CellChoice,
        use_parity: bool,
    ) -> Self {
        Self {
            data: SearchData::new(puzzle),
            threads,
            split_depth,
            cell_choice,
            use_parity,
            solutions: Vec::new(),
            nodes_visited: 0,
        }
    }

    fn choose_cell(&self, occupied: u64, prev: usize, remaining_mask: u32) -> Option<(usize, u64)> {
        match self.cell_choice {
            CellChoice::FirstFree => self.data.new_cube(occupied, prev),
            CellChoice::Mch => self.data.most_constrained_cube(occupied, remaining_mask),
            CellChoice::Hybrid(threshold) => {
                if (remaining_mask.count_ones() as usize) <= threshold {
                    self.data.most_constrained_cube(occupied, remaining_mask)
                } else {
                    self.data.new_cube(occupied, prev)
                }
            }
        }
    }

    pub fn new_hybrid(
        puzzle: Puzzle,
        threads: Option<usize>,
        split_depth: usize,
        threshold: usize,
        use_parity: bool,
    ) -> Self {
        Self::new_with_choice(
            puzzle,
            threads,
            split_depth,
            CellChoice::Hybrid(threshold),
            use_parity,
        )
    }

    fn build_frontier(&self, state: FrontierState, depth: usize, out: &mut Vec<FrontierState>) {
        if depth >= self.split_depth || state.remaining_mask == 0 {
            out.push(state);
            return;
        }

        let (cube, mask) = match self.choose_cell(state.occupied, state.prev, state.remaining_mask)
        {
            Some(v) => v,
            None => {
                out.push(state);
                return;
            }
        };

        let (ordered, ordered_len) = self
            .data
            .ordered_pieces_for_cell(cube, state.remaining_mask);
        if ordered_len == 0 {
            return;
        }

        for &pid in ordered.iter().take(ordered_len) {
            for &placement in &self.data.bit_pieces[pid].possible_by_cell[cube] {
                if placement & state.occupied != 0 || placement & mask == 0 {
                    continue;
                }

                let new_occupied = state.occupied | placement;
                let next_remaining = state.remaining_mask & !(1u32 << pid);

                if !self.data.can_pieces_fit(new_occupied, next_remaining) {
                    continue;
                }
                if self.use_parity && !self.data.parity_possible(new_occupied, next_remaining) {
                    continue;
                }
                if !self
                    .data
                    .has_full_coverage_simd(new_occupied, next_remaining)
                {
                    continue;
                }

                let mut placed = state.placed.clone();
                placed.push((pid, placement));
                self.build_frontier(
                    FrontierState {
                        occupied: new_occupied,
                        prev: cube,
                        remaining_mask: next_remaining,
                        placed,
                    },
                    depth + 1,
                    out,
                );
            }
        }
    }

    fn solve_from_frontier(
        &self,
        state: FrontierState,
        max_solutions: usize,
        found: &AtomicUsize,
        nodes: &AtomicUsize,
    ) -> Vec<Solution> {
        let mut out = Vec::new();
        let mut placed = state.placed;
        self.solve_board_parallel(
            state.occupied,
            state.prev,
            state.remaining_mask,
            &mut placed,
            max_solutions,
            found,
            nodes,
            &mut out,
        );
        out
    }

    fn solve_board_parallel(
        &self,
        occupied: u64,
        prev: usize,
        remaining_mask: u32,
        placed: &mut Solution,
        max_solutions: usize,
        found: &AtomicUsize,
        nodes: &AtomicUsize,
        out: &mut Vec<Solution>,
    ) {
        nodes.fetch_add(1, Ordering::Relaxed);

        if found.load(Ordering::Relaxed) >= max_solutions {
            return;
        }
        if remaining_mask == 0 {
            let mut cur = found.load(Ordering::Relaxed);
            loop {
                if cur >= max_solutions {
                    return;
                }
                match found.compare_exchange(cur, cur + 1, Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => {
                        out.push(placed.clone());
                        return;
                    }
                    Err(next) => cur = next,
                }
            }
        }

        let (cube, mask) = match self.choose_cell(occupied, prev, remaining_mask) {
            Some(v) => v,
            None => return,
        };

        let (ordered, ordered_len) = self.data.ordered_pieces_for_cell(cube, remaining_mask);
        if ordered_len == 0 {
            return;
        }

        for &pid in ordered.iter().take(ordered_len) {
            for &placement in &self.data.bit_pieces[pid].possible_by_cell[cube] {
                if found.load(Ordering::Relaxed) >= max_solutions {
                    return;
                }
                if placement & occupied != 0 || placement & mask == 0 {
                    continue;
                }

                let new_occupied = occupied | placement;
                let next_remaining = remaining_mask & !(1u32 << pid);

                if !self.data.can_pieces_fit(new_occupied, next_remaining) {
                    continue;
                }
                if self.use_parity && !self.data.parity_possible(new_occupied, next_remaining) {
                    continue;
                }
                if !self
                    .data
                    .has_full_coverage_simd(new_occupied, next_remaining)
                {
                    continue;
                }

                placed.push((pid, placement));
                self.solve_board_parallel(
                    new_occupied,
                    cube,
                    next_remaining,
                    placed,
                    max_solutions,
                    found,
                    nodes,
                    out,
                );
                placed.pop();
            }
        }
    }
}

impl CubeSolver for RayonSolver {
    fn piece_count(&self) -> usize {
        self.data.piece_count()
    }

    fn placements_count(&self, piece_id: usize) -> usize {
        self.data.placements_count(piece_id)
    }

    fn nodes_visited(&self) -> usize {
        self.nodes_visited
    }

    fn solve(&mut self, max_solutions: usize) -> Vec<Solution> {
        self.solutions.clear();
        self.nodes_visited = 0;

        let (fixed_piece, starts) = self.data.constrain_start();
        let all_mask = if self.data.piece_count() == 32 {
            u32::MAX
        } else {
            (1u32 << self.data.piece_count()) - 1
        };
        let remaining_mask = all_mask & !(1u32 << fixed_piece);

        let mut frontier = Vec::new();
        for start in starts {
            let placed = vec![(fixed_piece, start)];
            self.build_frontier(
                FrontierState {
                    occupied: start,
                    prev: 0,
                    remaining_mask,
                    placed,
                },
                0,
                &mut frontier,
            );
        }

        let found = Arc::new(AtomicUsize::new(0));
        let nodes = Arc::new(AtomicUsize::new(0));
        let found_ref = found.clone();
        let nodes_ref = nodes.clone();

        let work = || {
            frontier
                .into_par_iter()
                .map(|state| self.solve_from_frontier(state, max_solutions, &found_ref, &nodes_ref))
                .collect::<Vec<Vec<Solution>>>()
        };

        let chunked = if let Some(t) = self.threads {
            rayon::ThreadPoolBuilder::new()
                .num_threads(t)
                .build()
                .expect("failed to build rayon thread pool")
                .install(work)
        } else {
            work()
        };

        for mut chunk in chunked {
            for sol in chunk.drain(..) {
                if self.solutions.len() >= max_solutions {
                    break;
                }
                self.solutions.push(sol);
            }
            if self.solutions.len() >= max_solutions {
                break;
            }
        }

        self.nodes_visited = nodes.load(Ordering::Relaxed);
        self.solutions.clone()
    }

    fn show_solution(&self, solution: &[(usize, u64)]) {
        self.data.show_solution(solution);
    }
}
