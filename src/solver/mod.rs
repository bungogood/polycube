pub mod placements;
pub mod rotations;
pub mod search;

pub type Solution = Vec<(usize, u64)>;

pub trait CubeSolver {
    fn piece_count(&self) -> usize;
    fn placements_count(&self, piece_id: usize) -> usize;
    fn nodes_visited(&self) -> usize;
    fn solve(&mut self, max_solutions: usize) -> Vec<Solution>;
    fn show_solution(&self, solution: &[(usize, u64)]);
}

pub use rotations::unique_rotations;
pub use search::{BaselineSolver, MchSolver, RayonSolver, Solver};
