//! Hex-node and Up/Down triangle topology matching Die Siedler II (v1.51).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HexNode {
    pub x: u16,
    pub y: u16,
}

impl HexNode {
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }

    #[inline]
    pub const fn index(self, width: u16) -> usize {
        (self.y as usize) * (width as usize) + (self.x as usize)
    }
}

/// The 6 canonical Settlers II edge directions around a hex node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum HexDir {
    West = 0,
    NorthWest = 1,
    NorthEast = 2,
    East = 3,
    SouthEast = 4,
    SouthWest = 5,
}

impl HexDir {
    pub const ALL: [HexDir; 6] = [
        HexDir::West,
        HexDir::NorthWest,
        HexDir::NorthEast,
        HexDir::East,
        HexDir::SouthEast,
        HexDir::SouthWest,
    ];

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            HexDir::West => HexDir::East,
            HexDir::NorthWest => HexDir::SouthEast,
            HexDir::NorthEast => HexDir::SouthWest,
            HexDir::East => HexDir::West,
            HexDir::SouthEast => HexDir::NorthWest,
            HexDir::SouthWest => HexDir::NorthEast,
        }
    }
}

/// Step from `node` in direction `dir` on a toroidal (wrapping) Settlers II grid of `(width, height)`.
#[inline]
pub fn step_toroidal(node: HexNode, dir: HexDir, width: u16, height: u16) -> HexNode {
    let w = width as i32;
    let h = height as i32;
    let x = node.x as i32;
    let y = node.y as i32;
    let odd = (y & 1) != 0;

    let (nx, ny) = match (dir, odd) {
        (HexDir::West, _) => (x - 1, y),
        (HexDir::East, _) => (x + 1, y),
        (HexDir::NorthWest, false) => (x - 1, y - 1),
        (HexDir::NorthEast, false) => (x, y - 1),
        (HexDir::SouthEast, false) => (x, y + 1),
        (HexDir::SouthWest, false) => (x - 1, y + 1),
        (HexDir::NorthWest, true) => (x, y - 1),
        (HexDir::NorthEast, true) => (x + 1, y - 1),
        (HexDir::SouthEast, true) => (x + 1, y + 1),
        (HexDir::SouthWest, true) => (x, y + 1),
    };

    HexNode {
        x: nx.rem_euclid(w) as u16,
        y: ny.rem_euclid(h) as u16,
    }
}

/// Step from `node` in direction `dir` without wrapping (returns `None` outside map bounds).
#[inline]
pub fn step_clamped(node: HexNode, dir: HexDir, width: u16, height: u16) -> Option<HexNode> {
    let w = width as i32;
    let h = height as i32;
    let x = node.x as i32;
    let y = node.y as i32;
    let odd = (y & 1) != 0;

    let (nx, ny) = match (dir, odd) {
        (HexDir::West, _) => (x - 1, y),
        (HexDir::East, _) => (x + 1, y),
        (HexDir::NorthWest, false) => (x - 1, y - 1),
        (HexDir::NorthEast, false) => (x, y - 1),
        (HexDir::SouthEast, false) => (x, y + 1),
        (HexDir::SouthWest, false) => (x - 1, y + 1),
        (HexDir::NorthWest, true) => (x, y - 1),
        (HexDir::NorthEast, true) => (x + 1, y - 1),
        (HexDir::SouthEast, true) => (x + 1, y + 1),
        (HexDir::SouthWest, true) => (x, y + 1),
    };

    if nx >= 0 && nx < w && ny >= 0 && ny < h {
        Some(HexNode {
            x: nx as u16,
            y: ny as u16,
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposite_step_returns_to_origin_for_even_and_odd_rows() {
        for y in [4u16, 5u16] {
            let start = HexNode::new(10, y);
            for dir in HexDir::ALL {
                let n = step_toroidal(start, dir, 64, 64);
                let back = step_toroidal(n, dir.opposite(), 64, 64);
                assert_eq!(back, start, "roundtrip failed for y={y} dir={dir:?}");
            }
        }
    }
}
