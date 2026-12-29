//! Settlers II wares, the 12 craft tools, and settlement professions.

use crate::wares::WareType;
use serde::{Deserialize, Serialize};

/// All transportable wares in the economy.
///
/// The first 31 variants mirror the classic Settlers II ware table (logs/wood,
/// boards, granite, pig, grain, flour, fish, ham, bread, water, beer, coal,
/// iron ore, gold ore, iron, gold coins, 12 tools, sword, shield, rowboat).
/// `TransportShip` and `Donkey` extend the table with the campaign transport
/// ship and the donkey-breeding output required by the roadmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Ware {
    Wood = 0,
    Boards = 1,
    Granite = 2,
    Pig = 3,
    Grain = 4,
    Flour = 5,
    Fish = 6,
    Ham = 7,
    Bread = 8,
    Water = 9,
    Beer = 10,
    Coal = 11,
    IronOre = 12,
    GoldOre = 13,
    Iron = 14,
    GoldCoin = 15,
    Tongs = 16,
    Axe = 17,
    Saw = 18,
    Pickaxe = 19,
    Hammer = 20,
    Shovel = 21,
    Crucible = 22,
    Rod = 23,
    Scythe = 24,
    Cleaver = 25,
    RollingPin = 26,
    Bow = 27,
    Sword = 28,
    Shield = 29,
    Rowboat = 30,
    TransportShip = 31,
    Donkey = 32,
}

pub const WARE_COUNT: usize = 33;

impl Ware {
    pub const ALL: [Ware; WARE_COUNT] = [
        Ware::Wood,
        Ware::Boards,
        Ware::Granite,
        Ware::Pig,
        Ware::Grain,
        Ware::Flour,
        Ware::Fish,
        Ware::Ham,
        Ware::Bread,
        Ware::Water,
        Ware::Beer,
        Ware::Coal,
        Ware::IronOre,
        Ware::GoldOre,
        Ware::Iron,
        Ware::GoldCoin,
        Ware::Tongs,
        Ware::Axe,
        Ware::Saw,
        Ware::Pickaxe,
        Ware::Hammer,
        Ware::Shovel,
        Ware::Crucible,
        Ware::Rod,
        Ware::Scythe,
        Ware::Cleaver,
        Ware::RollingPin,
        Ware::Bow,
        Ware::Sword,
        Ware::Shield,
        Ware::Rowboat,
        Ware::TransportShip,
        Ware::Donkey,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Maps this economy ware onto the physical logistics ware catalog from #63.
    /// Transport ships and donkeys are handled by the shipyard/Eselstraße systems directly.
    pub const fn to_logistics(self) -> Option<WareType> {
        Some(match self {
            Ware::Wood => WareType::Wood,
            Ware::Boards => WareType::Board,
            Ware::Granite => WareType::Stone,
            Ware::Pig => WareType::Pig,
            Ware::Grain => WareType::Grain,
            Ware::Flour => WareType::Flour,
            Ware::Fish => WareType::Fish,
            Ware::Ham => WareType::Meat,
            Ware::Bread => WareType::Bread,
            Ware::Water => WareType::Water,
            Ware::Beer => WareType::Beer,
            Ware::Coal => WareType::Coal,
            Ware::IronOre => WareType::IronOre,
            Ware::GoldOre => WareType::GoldOre,
            Ware::Iron => WareType::IronBar,
            Ware::GoldCoin => WareType::GoldCoin,
            Ware::Tongs => WareType::Tongs,
            Ware::Axe => WareType::Axe,
            Ware::Saw => WareType::Saw,
            Ware::Pickaxe => WareType::Pickaxe,
            Ware::Hammer => WareType::Hammer,
            Ware::Shovel => WareType::Shovel,
            Ware::Crucible => WareType::Crucible,
            Ware::Rod => WareType::RodAndLine,
            Ware::Scythe => WareType::Scythe,
            Ware::Cleaver => WareType::Cleaver,
            Ware::RollingPin => WareType::RollingPin,
            Ware::Bow => WareType::Bow,
            Ware::Sword => WareType::Sword,
            Ware::Shield => WareType::Shield,
            Ware::Rowboat => WareType::Rowboat,
            Ware::TransportShip | Ware::Donkey => return None,
        })
    }

    pub const fn from_logistics(ware: WareType) -> Self {
        match ware {
            WareType::Wood => Ware::Wood,
            WareType::Board => Ware::Boards,
            WareType::Stone => Ware::Granite,
            WareType::Pig => Ware::Pig,
            WareType::Grain => Ware::Grain,
            WareType::Flour => Ware::Flour,
            WareType::Fish => Ware::Fish,
            WareType::Meat => Ware::Ham,
            WareType::Bread => Ware::Bread,
            WareType::Water => Ware::Water,
            WareType::Beer => Ware::Beer,
            WareType::Coal => Ware::Coal,
            WareType::IronOre => Ware::IronOre,
            WareType::GoldOre => Ware::GoldOre,
            WareType::IronBar => Ware::Iron,
            WareType::GoldCoin => Ware::GoldCoin,
            WareType::Tongs => Ware::Tongs,
            WareType::Axe => Ware::Axe,
            WareType::Saw => Ware::Saw,
            WareType::Pickaxe => Ware::Pickaxe,
            WareType::Hammer => Ware::Hammer,
            WareType::Shovel => Ware::Shovel,
            WareType::Crucible => Ware::Crucible,
            WareType::RodAndLine => Ware::Rod,
            WareType::Scythe => Ware::Scythe,
            WareType::Cleaver => Ware::Cleaver,
            WareType::RollingPin => Ware::RollingPin,
            WareType::Bow => Ware::Bow,
            WareType::Sword => Ware::Sword,
            WareType::Shield => Ware::Shield,
            WareType::Rowboat => Ware::Rowboat,
        }
    }

    pub const fn name_de(self) -> &'static str {
        match self {
            Ware::Wood => "Baumstämme",
            Ware::Boards => "Bretter",
            Ware::Granite => "Granit",
            Ware::Pig => "Schweine",
            Ware::Grain => "Getreide",
            Ware::Flour => "Mehl",
            Ware::Fish => "Fisch",
            Ware::Ham => "Schinken",
            Ware::Bread => "Brot",
            Ware::Water => "Wasser",
            Ware::Beer => "Bier",
            Ware::Coal => "Kohle",
            Ware::IronOre => "Eisenerz",
            Ware::GoldOre => "Golderz",
            Ware::Iron => "Eisen",
            Ware::GoldCoin => "Goldmünzen",
            Ware::Tongs => "Zange",
            Ware::Axe => "Axt",
            Ware::Saw => "Säge",
            Ware::Pickaxe => "Spitzhacke",
            Ware::Hammer => "Hammer",
            Ware::Shovel => "Schaufel",
            Ware::Crucible => "Schmelzpfanne",
            Ware::Rod => "Angel",
            Ware::Scythe => "Sense",
            Ware::Cleaver => "Fleischerbeil",
            Ware::RollingPin => "Nudelholz",
            Ware::Bow => "Bogen",
            Ware::Sword => "Schwert",
            Ware::Shield => "Schild",
            Ware::Rowboat => "Ruderboot",
            Ware::TransportShip => "Segelschiff",
            Ware::Donkey => "Esel",
        }
    }

    /// Wares the mines accept as food.
    #[inline]
    pub const fn is_food(self) -> bool {
        matches!(self, Ware::Fish | Ware::Bread | Ware::Ham)
    }

    #[inline]
    pub const fn is_tool(self) -> bool {
        matches!(
            self,
            Ware::Tongs
                | Ware::Axe
                | Ware::Saw
                | Ware::Pickaxe
                | Ware::Hammer
                | Ware::Shovel
                | Ware::Crucible
                | Ware::Rod
                | Ware::Scythe
                | Ware::Cleaver
                | Ware::RollingPin
                | Ware::Bow
        )
    }

    #[inline]
    pub const fn as_tool(self) -> Option<Tool> {
        match self {
            Ware::Tongs => Some(Tool::Tongs),
            Ware::Axe => Some(Tool::Axe),
            Ware::Saw => Some(Tool::Saw),
            Ware::Pickaxe => Some(Tool::Pickaxe),
            Ware::Hammer => Some(Tool::Hammer),
            Ware::Shovel => Some(Tool::Shovel),
            Ware::Crucible => Some(Tool::Crucible),
            Ware::Rod => Some(Tool::Rod),
            Ware::Scythe => Some(Tool::Scythe),
            Ware::Cleaver => Some(Tool::Cleaver),
            Ware::RollingPin => Some(Tool::RollingPin),
            Ware::Bow => Some(Tool::Bow),
            _ => None,
        }
    }
}

/// The 12 tools produced by the toolmaker (`Schlosserei`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Tool {
    Tongs = 0,
    Axe = 1,
    Saw = 2,
    Pickaxe = 3,
    Hammer = 4,
    Shovel = 5,
    Crucible = 6,
    Rod = 7,
    Scythe = 8,
    Cleaver = 9,
    RollingPin = 10,
    Bow = 11,
}

pub const TOOL_COUNT: usize = 12;

impl Tool {
    pub const ALL: [Tool; TOOL_COUNT] = [
        Tool::Tongs,
        Tool::Axe,
        Tool::Saw,
        Tool::Pickaxe,
        Tool::Hammer,
        Tool::Shovel,
        Tool::Crucible,
        Tool::Rod,
        Tool::Scythe,
        Tool::Cleaver,
        Tool::RollingPin,
        Tool::Bow,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn ware(self) -> Ware {
        match self {
            Tool::Tongs => Ware::Tongs,
            Tool::Axe => Ware::Axe,
            Tool::Saw => Ware::Saw,
            Tool::Pickaxe => Ware::Pickaxe,
            Tool::Hammer => Ware::Hammer,
            Tool::Shovel => Ware::Shovel,
            Tool::Crucible => Ware::Crucible,
            Tool::Rod => Ware::Rod,
            Tool::Scythe => Ware::Scythe,
            Tool::Cleaver => Ware::Cleaver,
            Tool::RollingPin => Ware::RollingPin,
            Tool::Bow => Ware::Bow,
        }
    }

    pub const fn name_de(self) -> &'static str {
        self.ware().name_de()
    }

    /// Every tool except the rolling pin (`Nudelholz`) also needs one iron bar.
    #[inline]
    pub const fn needs_iron(self) -> bool {
        !matches!(self, Tool::RollingPin)
    }

    /// Profession automatically recruited from this tool in HQ/warehouse.
    pub const fn profession(self) -> Profession {
        match self {
            Tool::Tongs => Profession::Toolmaker,
            Tool::Axe => Profession::Lumberjack,
            Tool::Saw => Profession::Carpenter,
            Tool::Pickaxe => Profession::Miner,
            Tool::Hammer => Profession::Builder,
            Tool::Shovel => Profession::Forester,
            Tool::Crucible => Profession::IronFounder,
            Tool::Rod => Profession::Fisherman,
            Tool::Scythe => Profession::Farmer,
            Tool::Cleaver => Profession::Butcher,
            Tool::RollingPin => Profession::Baker,
            Tool::Bow => Profession::Hunter,
        }
    }
}

/// Settlement professions (workers, specialists and military).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Profession {
    Assistant = 0,
    Builder = 1,
    Planner = 2,
    Lumberjack = 3,
    Forester = 4,
    Stonecutter = 5,
    Fisherman = 6,
    Hunter = 7,
    Carpenter = 8,
    Farmer = 9,
    PigFarmer = 10,
    DonkeyFarmer = 11,
    Miller = 12,
    Baker = 13,
    Butcher = 14,
    Brewer = 15,
    Miner = 16,
    IronFounder = 17,
    Smith = 18,
    MintMaster = 19,
    Toolmaker = 20,
    Shipwright = 21,
    Scholar = 22,
    Scout = 23,
    Soldier = 24,
    Carrier = 25,
    Geologist = 26,
}

pub const PROFESSION_COUNT: usize = 27;

impl Profession {
    pub const ALL: [Profession; PROFESSION_COUNT] = [
        Profession::Assistant,
        Profession::Builder,
        Profession::Planner,
        Profession::Lumberjack,
        Profession::Forester,
        Profession::Stonecutter,
        Profession::Fisherman,
        Profession::Hunter,
        Profession::Carpenter,
        Profession::Farmer,
        Profession::PigFarmer,
        Profession::DonkeyFarmer,
        Profession::Miller,
        Profession::Baker,
        Profession::Butcher,
        Profession::Brewer,
        Profession::Miner,
        Profession::IronFounder,
        Profession::Smith,
        Profession::MintMaster,
        Profession::Toolmaker,
        Profession::Shipwright,
        Profession::Scholar,
        Profession::Scout,
        Profession::Soldier,
        Profession::Carrier,
        Profession::Geologist,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn name_de(self) -> &'static str {
        match self {
            Profession::Assistant => "Gehilfe",
            Profession::Builder => "Bauarbeiter",
            Profession::Planner => "Planierer",
            Profession::Lumberjack => "Holzfäller",
            Profession::Forester => "Förster",
            Profession::Stonecutter => "Steinmetz",
            Profession::Fisherman => "Fischer",
            Profession::Hunter => "Jäger",
            Profession::Carpenter => "Schreiner",
            Profession::Farmer => "Bauer",
            Profession::PigFarmer => "Schweinehirt",
            Profession::DonkeyFarmer => "Eselzüchter",
            Profession::Miller => "Müller",
            Profession::Baker => "Bäcker",
            Profession::Butcher => "Metzger",
            Profession::Brewer => "Bierbrauer",
            Profession::Miner => "Bergarbeiter",
            Profession::IronFounder => "Eisengießer",
            Profession::Smith => "Schmied",
            Profession::MintMaster => "Münzpräger",
            Profession::Toolmaker => "Schlosser",
            Profession::Shipwright => "Schiffbauer",
            Profession::Scholar => "Gelehrter",
            Profession::Scout => "Erkunder",
            Profession::Soldier => "Soldat",
            Profession::Carrier => "Träger",
            Profession::Geologist => "Geologe",
        }
    }

    /// Tool that must be issued from the warehouse to hire this profession.
    pub const fn required_tool(self) -> Option<Tool> {
        match self {
            Profession::Lumberjack => Some(Tool::Axe),
            Profession::Forester => Some(Tool::Shovel),
            Profession::Stonecutter => Some(Tool::Pickaxe),
            Profession::Fisherman => Some(Tool::Rod),
            Profession::Hunter => Some(Tool::Bow),
            Profession::Carpenter => Some(Tool::Saw),
            Profession::Farmer => Some(Tool::Scythe),
            Profession::Baker => Some(Tool::RollingPin),
            Profession::Butcher => Some(Tool::Cleaver),
            Profession::Miner => Some(Tool::Pickaxe),
            Profession::IronFounder => Some(Tool::Crucible),
            Profession::Smith => Some(Tool::Hammer),
            Profession::MintMaster => Some(Tool::Crucible),
            Profession::Toolmaker => Some(Tool::Tongs),
            Profession::Shipwright => Some(Tool::Hammer),
            Profession::Scholar => Some(Tool::Hammer),
            Profession::Scout => Some(Tool::Bow),
            Profession::Builder => Some(Tool::Hammer),
            Profession::Planner => Some(Tool::Shovel),
            Profession::Assistant
            | Profession::PigFarmer
            | Profession::DonkeyFarmer
            | Profession::Miller
            | Profession::Brewer
            | Profession::Soldier
            | Profession::Carrier
            | Profession::Geologist => None,
        }
    }

    pub const fn from_tool(tool: Tool) -> Self {
        tool.profession()
    }
}

/// Addressable item inside a warehouse/HQ lock & release table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StorageItem {
    Ware(Ware),
    Profession(Profession),
}

impl StorageItem {
    pub const fn name_de(self) -> &'static str {
        match self {
            StorageItem::Ware(w) => w.name_de(),
            StorageItem::Profession(p) => p.name_de(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ware_and_tool_tables_are_consistent() {
        assert_eq!(Ware::ALL.len(), WARE_COUNT);
        assert_eq!(Tool::ALL.len(), TOOL_COUNT);
        assert_eq!(Profession::ALL.len(), PROFESSION_COUNT);
        for (i, w) in Ware::ALL.iter().enumerate() {
            assert_eq!(w.index(), i);
            assert!(!w.name_de().is_empty());
        }
        for t in Tool::ALL {
            assert_eq!(t.ware().as_tool(), Some(t));
            assert_eq!(Tool::ALL[t.index()], t);
        }
        assert_eq!(Profession::ALL.len(), 27);
        for w in Ware::ALL {
            if let Some(log) = w.to_logistics() {
                assert_eq!(Ware::from_logistics(log), w);
            }
        }
    }
}
