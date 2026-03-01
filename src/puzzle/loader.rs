use crate::puzzle::{Color, Coord, Piece, Puzzle};
use std::path::Path;

#[derive(Debug, serde::Deserialize)]
struct YamlPiece {
    name: String,
    color: String,
    coords: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct YamlPuzzle {
    title: String,
    size: [i32; 3],
    pieces: Vec<YamlPiece>,
}

pub fn load_puzzle(path: &Path) -> Result<Puzzle, Box<dyn std::error::Error>> {
    let content = std::fs::read_to_string(path)?;
    let yaml: YamlPuzzle = serde_yaml::from_str(&content)?;

    let pieces: Vec<Piece> = yaml
        .pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let blocks: Vec<Coord> = p
                .coords
                .iter()
                .filter_map(|s| {
                    let mut chars = s.chars();
                    let x = chars.next()?.to_digit(10)? as i32;
                    let y = chars.next()?.to_digit(10)? as i32;
                    let z = chars.next()?.to_digit(10)? as i32;
                    Some(Coord::new(x, y, z))
                })
                .collect();

            Piece {
                name: p.name.clone(),
                piece_id: i,
                color: Color::from_str(&p.color),
                blocks,
            }
        })
        .collect();

    Ok(Puzzle {
        title: yaml.title,
        size: yaml.size,
        pieces,
    })
}
