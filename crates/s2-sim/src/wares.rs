//! Complete Settlers II (v1.51) ware catalog (all materials, foods, metals, weapons, boats & 12 tools)
//! and configurable per-player transport priority table.

use crate::hash::CanonicalHasher;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum WareType {
    // Raw & construction materials
    Wood = 0,
    Board = 1,
    Stone = 2,
    // Agriculture & food
    Grain = 3,
    Flour = 4,
    Bread = 5,
    Water = 6,
    Beer = 7,
    Pig = 8,
    Meat = 9,
    Fish = 10,
    // Mining & metallurgy
    Coal = 11,
    IronOre = 12,
    GoldOre = 13,
    IronBar = 14,
    GoldCoin = 15,
    // Military & maritime
    Sword = 16,
    Shield = 17,
    Rowboat = 18,
    // All 12 Tools (Schlosserei)
    Tongs = 19,
    Hammer = 20,
    Axe = 21,
    Saw = 22,
    Pickaxe = 23,
    Shovel = 24,
    Crucible = 25,
    RodAndLine = 26,
    Scythe = 27,
    Cleaver = 28,
    RollingPin = 29,
    Bow = 30,
}

impl WareType {
    pub const COUNT: usize = 31;

    pub const ALL: [WareType; Self::COUNT] = [
        WareType::Wood,
        WareType::Board,
        WareType::Stone,
        WareType::Grain,
        WareType::Flour,
        WareType::Bread,
        WareType::Water,
        WareType::Beer,
        WareType::Pig,
        WareType::Meat,
        WareType::Fish,
        WareType::Coal,
        WareType::IronOre,
        WareType::GoldOre,
        WareType::IronBar,
        WareType::GoldCoin,
        WareType::Sword,
        WareType::Shield,
        WareType::Rowboat,
        WareType::Tongs,
        WareType::Hammer,
        WareType::Axe,
        WareType::Saw,
        WareType::Pickaxe,
        WareType::Shovel,
        WareType::Crucible,
        WareType::RodAndLine,
        WareType::Scythe,
        WareType::Cleaver,
        WareType::RollingPin,
        WareType::Bow,
    ];

    pub const TOOLS_12: [WareType; 12] = [
        WareType::Tongs,
        WareType::Hammer,
        WareType::Axe,
        WareType::Saw,
        WareType::Pickaxe,
        WareType::Shovel,
        WareType::Crucible,
        WareType::RodAndLine,
        WareType::Scythe,
        WareType::Cleaver,
        WareType::RollingPin,
        WareType::Bow,
    ];

    pub const fn from_u8(v: u8) -> Option<Self> {
        if (v as usize) < Self::COUNT {
            Some(Self::ALL[v as usize])
        } else {
            None
        }
    }

    pub const fn name_de(self) -> &'static str {
        match self {
            Self::Wood => "Baumstamm",
            Self::Board => "Bretter",
            Self::Stone => "Stein",
            Self::Grain => "Getreide",
            Self::Flour => "Mehl",
            Self::Bread => "Brot",
            Self::Water => "Wasser",
            Self::Beer => "Bier",
            Self::Pig => "Schwein",
            Self::Meat => "Fleisch",
            Self::Fish => "Fisch",
            Self::Coal => "Kohle",
            Self::IronOre => "Eisenerz",
            Self::GoldOre => "Golderz",
            Self::IronBar => "Eisenbarren",
            Self::GoldCoin => "Goldmünze",
            Self::Sword => "Schwert",
            Self::Shield => "Schild",
            Self::Rowboat => "Ruderboot",
            Self::Tongs => "Zange",
            Self::Hammer => "Hammer",
            Self::Axe => "Axt",
            Self::Saw => "Säge",
            Self::Pickaxe => "Spitzhacke",
            Self::Shovel => "Schaufel",
            Self::Crucible => "Schmelztiegel",
            Self::RodAndLine => "Angel",
            Self::Scythe => "Sense",
            Self::Cleaver => "Beil",
            Self::RollingPin => "Nudelholz",
            Self::Bow => "Bogen",
        }
    }

    #[inline]
    pub const fn priority_group(self) -> WarePriorityGroup {
        match self {
            Self::GoldCoin => WarePriorityGroup::Coins,
            Self::Sword | Self::Shield => WarePriorityGroup::Weapons,
            Self::Beer => WarePriorityGroup::Beer,
            Self::IronBar | Self::IronOre => WarePriorityGroup::Iron,
            Self::GoldOre => WarePriorityGroup::Gold,
            Self::Coal => WarePriorityGroup::Coal,
            Self::Board => WarePriorityGroup::Boards,
            Self::Stone => WarePriorityGroup::Stones,
            Self::Grain | Self::Flour | Self::Pig => WarePriorityGroup::Agriculture,
            Self::Bread | Self::Meat | Self::Fish => WarePriorityGroup::MineFood,
            Self::Tongs
            | Self::Hammer
            | Self::Axe
            | Self::Saw
            | Self::Pickaxe
            | Self::Shovel
            | Self::Crucible
            | Self::RodAndLine
            | Self::Scythe
            | Self::Cleaver
            | Self::RollingPin
            | Self::Bow => WarePriorityGroup::Tools,
            Self::Rowboat => WarePriorityGroup::Boats,
            Self::Wood => WarePriorityGroup::RawWood,
            Self::Water => WarePriorityGroup::Water,
        }
    }
}

/// The 14 transport priority categories configurable in Settlers II's Transport Priorities window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum WarePriorityGroup {
    Coins = 0,
    Weapons = 1,
    Beer = 2,
    Iron = 3,
    Gold = 4,
    Coal = 5,
    Boards = 6,
    Stones = 7,
    MineFood = 8,
    Tools = 9,
    Agriculture = 10,
    RawWood = 11,
    Boats = 12,
    Water = 13,
}

impl WarePriorityGroup {
    pub const COUNT: usize = 14;

    pub const DEFAULT_ORDER: [WarePriorityGroup; Self::COUNT] = [
        Self::Coins,
        Self::Weapons,
        Self::Beer,
        Self::Boards,
        Self::Stones,
        Self::MineFood,
        Self::Tools,
        Self::Coal,
        Self::Iron,
        Self::Gold,
        Self::Agriculture,
        Self::RawWood,
        Self::Boats,
        Self::Water,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransportPriorityConfig {
    /// Ordered from highest priority (index 0) to lowest priority (index 13).
    pub order: [WarePriorityGroup; WarePriorityGroup::COUNT],
}

impl Default for TransportPriorityConfig {
    fn default() -> Self {
        Self {
            order: WarePriorityGroup::DEFAULT_ORDER,
        }
    }
}

impl TransportPriorityConfig {
    /// Lower rank number = higher dispatch priority (`0` is top priority).
    #[inline]
    pub fn rank(&self, ware: WareType) -> u8 {
        let g = ware.priority_group();
        self.order
            .iter()
            .position(|&x| x == g)
            .unwrap_or(WarePriorityGroup::COUNT - 1) as u8
    }

    pub fn move_group(&mut self, group: WarePriorityGroup, delta: i32) {
        if let Some(pos) = self.order.iter().position(|&x| x == group) {
            let target =
                (pos as i32 + delta).clamp(0, (WarePriorityGroup::COUNT - 1) as i32) as usize;
            if target != pos {
                let item = self.order[pos];
                if target < pos {
                    self.order.copy_within(target..pos, target + 1);
                } else {
                    self.order.copy_within((pos + 1)..=target, pos);
                }
                self.order[target] = item;
            }
        }
    }

    pub fn hash_into(&self, hasher: &mut CanonicalHasher) {
        for &g in &self.order {
            hasher.write_u8(g as u8);
        }
    }
}
