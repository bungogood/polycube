use clap::Parser;
use puzzle_cubes::puzzle::load_puzzle;
use puzzle_cubes::solver;
use puzzle_cubes::solver::{BaselineSolver, CubeSolver, MchSolver, RayonSolver, Solver};
use std::path::PathBuf;

#[derive(clap::ValueEnum, Clone, Debug)]
enum Engine {
    Baseline,
    Seq,
    Mch,
    Rayon,
    RayonMch,
    RayonHybrid,
}

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Path to puzzle YAML file
    #[arg(short, long, default_value = "puzzles/bedlam-cube.yaml")]
    puzzle: PathBuf,

    /// Maximum number of solutions to find
    #[arg(short, long, default_value_t = 1, conflicts_with = "all")]
    max_solutions: usize,

    /// Search for all solutions (no known count required)
    #[arg(long, default_value_t = false)]
    all: bool,

    /// Solver engine to use
    #[arg(long, value_enum, default_value_t = Engine::Seq)]
    engine: Engine,

    /// Thread count for rayon engine
    #[arg(long)]
    threads: Option<usize>,

    /// Frontier split depth for rayon engines
    #[arg(long, default_value_t = 2)]
    split_depth: usize,

    /// Enable parity/coloring prune
    #[arg(long, default_value_t = false)]
    parity: bool,

    /// For hybrid cell choice: use MCH when remaining pieces <= threshold
    #[arg(long, default_value_t = 7)]
    mch_threshold: usize,
}

fn main() {
    let args = Args::parse();

    println!("Loading puzzle from: {:?}", args.puzzle);
    let puzzle = match load_puzzle(&args.puzzle) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Error loading puzzle: {}", e);
            std::process::exit(1);
        }
    };

    println!("Puzzle: {}", puzzle.title);
    println!(
        "Size: {}x{}x{}",
        puzzle.size[0], puzzle.size[1], puzzle.size[2]
    );
    println!("Pieces: {}\n", puzzle.pieces.len());

    let total_blocks: usize = puzzle.pieces.iter().map(|p| p.blocks.len()).sum();
    println!("Total blocks: {}", total_blocks);
    println!(
        "Total cells: {}",
        puzzle.size[0] * puzzle.size[1] * puzzle.size[2]
    );

    for piece in puzzle.pieces.iter() {
        let rots = solver::unique_rotations(piece);
        println!(
            "{} {}: {} blocks, {} unique orientations",
            piece.char_id(),
            piece.colored_name(),
            piece.blocks.len(),
            rots.len()
        );
    }

    println!("\nBuilding solver...");
    let mut solver: Box<dyn CubeSolver> = match args.engine {
        Engine::Baseline => Box::new(BaselineSolver::new(puzzle)),
        Engine::Seq => Box::new(Solver::new_with_parity(puzzle, args.parity)),
        Engine::Mch => Box::new(MchSolver::new_with_parity(puzzle, args.parity)),
        Engine::Rayon => Box::new(RayonSolver::new_with_split_depth(
            puzzle,
            args.threads,
            args.split_depth,
            false,
            args.parity,
        )),
        Engine::RayonMch => Box::new(RayonSolver::new_with_split_depth(
            puzzle,
            args.threads,
            args.split_depth,
            true,
            args.parity,
        )),
        Engine::RayonHybrid => Box::new(RayonSolver::new_hybrid(
            puzzle,
            args.threads,
            args.split_depth,
            args.mch_threshold,
            args.parity,
        )),
    };

    println!("Piece placement counts:");
    for i in 0..solver.piece_count() {
        println!("  Piece {}: {} placements", i, solver.placements_count(i));
    }

    let target_solutions = if args.all {
        usize::MAX
    } else {
        args.max_solutions
    };

    if args.all {
        println!("\nSearching for all solutions...");
    } else {
        println!("\nSearching for solutions (max {})...", args.max_solutions);
    }
    let start = std::time::Instant::now();
    let solutions = solver.solve(target_solutions);
    let elapsed = start.elapsed();

    println!(
        "\nFound {} solution(s) in {:?} ({} nodes visited)",
        solutions.len(),
        elapsed,
        solver.nodes_visited()
    );

    if !solutions.is_empty() {
        println!("\nFirst solution:");
        solver.show_solution(&solutions[0]);
    }
}
