use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Coord {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Coord {
    pub fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub fn to_index(&self, dims: &Coord) -> usize {
        (self.x + self.y * dims.x + self.z * dims.x * dims.y) as usize
    }

    pub fn from_index(index: usize, dims: &Coord) -> Coord {
        let x = index % dims.x as usize;
        let y = (index / dims.x as usize) % dims.y as usize;
        let z = index / (dims.x * dims.y) as usize;
        Coord {
            x: x as i32,
            y: y as i32,
            z: z as i32,
        }
    }

    pub fn in_bounds(&self, dims: &Coord) -> bool {
        self.x >= 0
            && self.x < dims.x
            && self.y >= 0
            && self.y < dims.y
            && self.z >= 0
            && self.z < dims.z
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Color {
    Red,
    Yellow,
    Blue,
    White,
}

impl Color {
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "red" => Color::Red,
            "yellow" => Color::Yellow,
            "blue" => Color::Blue,
            "white" => Color::White,
            _ => Color::White,
        }
    }

    #[allow(dead_code)]
    pub fn color(&self, s: &str) -> String {
        use colored::Colorize;
        match self {
            Color::Red => s.red().to_string(),
            Color::Yellow => s.yellow().to_string(),
            Color::Blue => s.blue().to_string(),
            Color::White => s.white().to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub name: String,
    pub piece_id: usize,
    pub color: Color,
    pub blocks: Vec<Coord>,
}

impl Piece {
    pub fn char_id(&self) -> char {
        match self.piece_id {
            0..=9 => (self.piece_id as u8 + b'0') as char,
            10..=35 => (self.piece_id as u8 + b'A' - 10) as char,
            _ => panic!("Invalid piece id"),
        }
    }

    #[allow(dead_code)]
    pub fn colored_id(&self) -> String {
        self.color.color(&self.char_id().to_string())
    }

    #[allow(dead_code)]
    pub fn colored_name(&self) -> String {
        self.color.color(&self.name)
    }

    pub fn normalise(&self) -> Piece {
        let min_x = self.blocks.iter().map(|c| c.x).min().unwrap();
        let min_y = self.blocks.iter().map(|c| c.y).min().unwrap();
        let min_z = self.blocks.iter().map(|c| c.z).min().unwrap();
        let blocks = self
            .blocks
            .iter()
            .map(|c| Coord {
                x: c.x - min_x,
                y: c.y - min_y,
                z: c.z - min_z,
            })
            .collect();
        Piece {
            name: self.name.clone(),
            piece_id: self.piece_id,
            color: self.color,
            blocks,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Puzzle {
    pub title: String,
    pub size: [i32; 3],
    pub pieces: Vec<Piece>,
}

impl Puzzle {
    pub fn dims(&self) -> Coord {
        Coord {
            x: self.size[0],
            y: self.size[1],
            z: self.size[2],
        }
    }

    pub fn total_cells(&self) -> usize {
        (self.size[0] * self.size[1] * self.size[2]) as usize
    }

    #[allow(dead_code)]
    pub fn show_bit(&self, bits: u64) {
        let dims = self.dims();
        for y in (0..dims.y).rev() {
            for z in 0..dims.z {
                for x in 0..dims.x {
                    let index = Coord { x, y, z }.to_index(&dims);
                    if bits & (1 << index) != 0 {
                        print!("X ");
                    } else {
                        print!(". ");
                    }
                }
                print!("  ");
            }
            println!();
        }
        println!();
    }

    #[allow(dead_code)]
    pub fn show(&self, occupied: u64, pieces: &[(usize, u64)]) {
        let dims = self.dims();
        for y in (0..dims.y).rev() {
            for z in 0..dims.z {
                for x in 0..dims.x {
                    let index = Coord { x, y, z }.to_index(&dims);
                    if occupied & (1 << index) != 0 {
                        for (id, bits) in pieces.iter() {
                            if *bits & (1 << index) != 0 {
                                print!("{} ", self.pieces[*id].colored_id());
                                break;
                            }
                        }
                    } else {
                        print!(". ");
                    }
                }
                print!("  ");
            }
            println!();
        }
    }
}
