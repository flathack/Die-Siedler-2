//! All Settlers II building types, construction costs, recipes and mine food preferences.

use crate::sites::BuildingSite;
use crate::ware::{Profession, Tool, Ware};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum BuildingCategory {
    Logistics = 0,
    BuildingMaterials = 1,
    Food = 2,
    Mining = 3,
    HeavyIndustry = 4,
    Military = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildCost {
    pub boards: u16,
    pub granite: u16,
}

/// Static definition of a production recipe (does not hold runtime state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeDef {
    pub inputs: &'static [(Ware, u16)],
    pub outputs: &'static [(Ware, u16)],
    /// One full production cycle at 100 % speed (`20 Hz` ticks).
    pub cycle_ticks: u32,
    /// Mines additionally need one unit of food per cycle.
    pub requires_food: bool,
}

/// Exact mine food preference from Settlers II.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MineFoodPreference {
    NotAMine,
    /// Preferred food gives 100 % speed; other foods are accepted at 50 %.
    Specific(Ware),
    /// Any food is accepted at 100 % speed (granite mine).
    Any,
}

impl MineFoodPreference {
    #[inline]
    pub const fn preferred(self) -> Option<Ware> {
        match self {
            MineFoodPreference::Specific(w) => Some(w),
            MineFoodPreference::NotAMine | MineFoodPreference::Any => None,
        }
    }

    /// Whether `food` is accepted at full (100 %) speed by this mine.
    #[inline]
    pub const fn is_full_speed(self, food: Ware) -> bool {
        match self {
            MineFoodPreference::Specific(preferred) => (food as u8) == (preferred as u8),
            MineFoodPreference::Any => food.is_food(),
            MineFoodPreference::NotAMine => false,
        }
    }
}

/// All 32 functional Settlers II building types (each with distinct architecture
/// IDs per nation, giving 128 nation-specific structures).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum BuildingKind {
    Headquarters = 0,
    Warehouse = 1,
    Harbor = 2,
    Lumberjack = 3,
    Forester = 4,
    Sawmill = 5,
    Quarry = 6,
    Fisherman = 7,
    Hunter = 8,
    Farm = 9,
    Mill = 10,
    Bakery = 11,
    PigFarm = 12,
    Slaughterhouse = 13,
    Well = 14,
    Brewery = 15,
    DonkeyFarm = 16,
    CoalMine = 17,
    IronMine = 18,
    GoldMine = 19,
    GraniteMine = 20,
    IronSmelter = 21,
    Mint = 22,
    Toolsmith = 23,
    Smith = 24,
    Shipyard = 25,
    Catapult = 26,
    Barracks = 27,
    Guardhouse = 28,
    Watchtower = 29,
    Fortress = 30,
    ScoutTower = 31,
}

pub const BUILDING_KIND_COUNT: usize = 32;

impl BuildingKind {
    pub const ALL: [BuildingKind; BUILDING_KIND_COUNT] = [
        BuildingKind::Headquarters,
        BuildingKind::Warehouse,
        BuildingKind::Harbor,
        BuildingKind::Lumberjack,
        BuildingKind::Forester,
        BuildingKind::Sawmill,
        BuildingKind::Quarry,
        BuildingKind::Fisherman,
        BuildingKind::Hunter,
        BuildingKind::Farm,
        BuildingKind::Mill,
        BuildingKind::Bakery,
        BuildingKind::PigFarm,
        BuildingKind::Slaughterhouse,
        BuildingKind::Well,
        BuildingKind::Brewery,
        BuildingKind::DonkeyFarm,
        BuildingKind::CoalMine,
        BuildingKind::IronMine,
        BuildingKind::GoldMine,
        BuildingKind::GraniteMine,
        BuildingKind::IronSmelter,
        BuildingKind::Mint,
        BuildingKind::Toolsmith,
        BuildingKind::Smith,
        BuildingKind::Shipyard,
        BuildingKind::Catapult,
        BuildingKind::Barracks,
        BuildingKind::Guardhouse,
        BuildingKind::Watchtower,
        BuildingKind::Fortress,
        BuildingKind::ScoutTower,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn name_de(self) -> &'static str {
        match self {
            BuildingKind::Headquarters => "Hauptquartier",
            BuildingKind::Warehouse => "Lagerhaus",
            BuildingKind::Harbor => "Hafen",
            BuildingKind::Lumberjack => "Holzfällerhütte",
            BuildingKind::Forester => "Forsthaus",
            BuildingKind::Sawmill => "Sägewerk",
            BuildingKind::Quarry => "Steinbruch",
            BuildingKind::Fisherman => "Fischerhütte",
            BuildingKind::Hunter => "Jägerhütte",
            BuildingKind::Farm => "Bauernhof",
            BuildingKind::Mill => "Mühle",
            BuildingKind::Bakery => "Bäckerei",
            BuildingKind::PigFarm => "Schweinezucht",
            BuildingKind::Slaughterhouse => "Schlachthof",
            BuildingKind::Well => "Brunnen",
            BuildingKind::Brewery => "Brauerei",
            BuildingKind::DonkeyFarm => "Eselzucht",
            BuildingKind::CoalMine => "Kohlebergwerk",
            BuildingKind::IronMine => "Eisenbergwerk",
            BuildingKind::GoldMine => "Goldbergwerk",
            BuildingKind::GraniteMine => "Granitbergwerk",
            BuildingKind::IronSmelter => "Eisenschmelze",
            BuildingKind::Mint => "Münzpräge",
            BuildingKind::Toolsmith => "Schlosserei",
            BuildingKind::Smith => "Waffen-/Rüstungsschmiede",
            BuildingKind::Shipyard => "Werft",
            BuildingKind::Catapult => "Katapult",
            BuildingKind::Barracks => "Baracke",
            BuildingKind::Guardhouse => "Wachstube",
            BuildingKind::Watchtower => "Wachturm",
            BuildingKind::Fortress => "Festung",
            BuildingKind::ScoutTower => "Spähturm",
        }
    }

    pub const fn category(self) -> BuildingCategory {
        match self {
            BuildingKind::Headquarters | BuildingKind::Warehouse | BuildingKind::Harbor => {
                BuildingCategory::Logistics
            }
            BuildingKind::Lumberjack
            | BuildingKind::Forester
            | BuildingKind::Sawmill
            | BuildingKind::Quarry => BuildingCategory::BuildingMaterials,
            BuildingKind::Fisherman
            | BuildingKind::Hunter
            | BuildingKind::Farm
            | BuildingKind::Mill
            | BuildingKind::Bakery
            | BuildingKind::PigFarm
            | BuildingKind::Slaughterhouse
            | BuildingKind::Well
            | BuildingKind::Brewery
            | BuildingKind::DonkeyFarm => BuildingCategory::Food,
            BuildingKind::CoalMine
            | BuildingKind::IronMine
            | BuildingKind::GoldMine
            | BuildingKind::GraniteMine => BuildingCategory::Mining,
            BuildingKind::IronSmelter
            | BuildingKind::Mint
            | BuildingKind::Toolsmith
            | BuildingKind::Smith
            | BuildingKind::Shipyard
            | BuildingKind::Catapult => BuildingCategory::HeavyIndustry,
            BuildingKind::Barracks
            | BuildingKind::Guardhouse
            | BuildingKind::Watchtower
            | BuildingKind::Fortress
            | BuildingKind::ScoutTower => BuildingCategory::Military,
        }
    }

    /// Original Settlers II construction costs (boards + granite blocks).
    pub const fn build_cost(self) -> BuildCost {
        let (boards, granite) = match self {
            BuildingKind::Headquarters => (0, 0),
            BuildingKind::Warehouse => (4, 3),
            BuildingKind::Harbor => (4, 6),
            BuildingKind::Lumberjack
            | BuildingKind::Forester
            | BuildingKind::Quarry
            | BuildingKind::Fisherman
            | BuildingKind::Hunter
            | BuildingKind::Well
            | BuildingKind::Barracks => (2, 0),
            BuildingKind::Sawmill
            | BuildingKind::Mill
            | BuildingKind::Bakery
            | BuildingKind::Slaughterhouse
            | BuildingKind::Brewery
            | BuildingKind::IronSmelter
            | BuildingKind::Mint
            | BuildingKind::Toolsmith
            | BuildingKind::Smith => (2, 2),
            BuildingKind::Guardhouse | BuildingKind::Shipyard => (2, 3),
            BuildingKind::Farm | BuildingKind::PigFarm | BuildingKind::DonkeyFarm => (3, 3),
            BuildingKind::CoalMine
            | BuildingKind::IronMine
            | BuildingKind::GoldMine
            | BuildingKind::GraniteMine
            | BuildingKind::ScoutTower => (4, 0),
            BuildingKind::Catapult => (4, 2),
            BuildingKind::Watchtower => (3, 5),
            BuildingKind::Fortress => (4, 7),
        };
        BuildCost { boards, granite }
    }

    /// Required building site class for placement on the hex grid.
    pub const fn placement_class(self) -> PlacementClass {
        match self {
            BuildingKind::Headquarters | BuildingKind::Warehouse => PlacementClass::House,
            BuildingKind::Harbor => PlacementClass::Harbor,
            BuildingKind::Lumberjack
            | BuildingKind::Forester
            | BuildingKind::Quarry
            | BuildingKind::Fisherman
            | BuildingKind::Hunter
            | BuildingKind::Well
            | BuildingKind::Barracks
            | BuildingKind::Guardhouse
            | BuildingKind::ScoutTower => PlacementClass::Hut,
            BuildingKind::Sawmill
            | BuildingKind::Mill
            | BuildingKind::Bakery
            | BuildingKind::Slaughterhouse
            | BuildingKind::Brewery
            | BuildingKind::IronSmelter
            | BuildingKind::Mint
            | BuildingKind::Toolsmith
            | BuildingKind::Smith
            | BuildingKind::Shipyard
            | BuildingKind::Catapult
            | BuildingKind::Watchtower => PlacementClass::House,
            BuildingKind::Farm
            | BuildingKind::PigFarm
            | BuildingKind::DonkeyFarm
            | BuildingKind::Fortress => PlacementClass::Castle,
            BuildingKind::CoalMine
            | BuildingKind::IronMine
            | BuildingKind::GoldMine
            | BuildingKind::GraniteMine => PlacementClass::Mine,
        }
    }

    #[inline]
    pub const fn can_place_on(self, site: BuildingSite) -> bool {
        match self.placement_class() {
            PlacementClass::Any => true,
            PlacementClass::Hut => site.can_place_hut(),
            PlacementClass::House => site.can_place_house(),
            PlacementClass::Castle => site.can_place_castle(),
            PlacementClass::Mine => site.can_place_mine(),
            PlacementClass::Harbor => site.can_place_harbor(),
        }
    }

    /// Profession needed to operate the building (`None` for logistics, military and catapult).
    pub const fn required_profession(self) -> Option<Profession> {
        match self {
            BuildingKind::Headquarters
            | BuildingKind::Warehouse
            | BuildingKind::Harbor
            | BuildingKind::Barracks
            | BuildingKind::Guardhouse
            | BuildingKind::Watchtower
            | BuildingKind::Fortress => None,
            BuildingKind::Lumberjack => Some(Profession::Lumberjack),
            BuildingKind::Forester => Some(Profession::Forester),
            BuildingKind::Sawmill => Some(Profession::Carpenter),
            BuildingKind::Quarry => Some(Profession::Stonecutter),
            BuildingKind::Fisherman => Some(Profession::Fisherman),
            BuildingKind::Hunter => Some(Profession::Hunter),
            BuildingKind::Farm => Some(Profession::Farmer),
            BuildingKind::Mill => Some(Profession::Miller),
            BuildingKind::Bakery => Some(Profession::Baker),
            BuildingKind::PigFarm => Some(Profession::PigFarmer),
            BuildingKind::Slaughterhouse => Some(Profession::Butcher),
            BuildingKind::Well => Some(Profession::Assistant),
            BuildingKind::Brewery => Some(Profession::Brewer),
            BuildingKind::DonkeyFarm => Some(Profession::DonkeyFarmer),
            BuildingKind::CoalMine
            | BuildingKind::IronMine
            | BuildingKind::GoldMine
            | BuildingKind::GraniteMine => Some(Profession::Miner),
            BuildingKind::IronSmelter => Some(Profession::IronFounder),
            BuildingKind::Mint => Some(Profession::MintMaster),
            BuildingKind::Toolsmith => Some(Profession::Toolmaker),
            BuildingKind::Smith => Some(Profession::Smith),
            BuildingKind::Shipyard => Some(Profession::Shipwright),
            BuildingKind::Catapult => Some(Profession::Assistant),
            BuildingKind::ScoutTower => Some(Profession::Scout),
        }
    }

    #[inline]
    pub const fn required_tool(self) -> Option<Tool> {
        match self.required_profession() {
            Some(p) => p.required_tool(),
            None => None,
        }
    }

    #[inline]
    pub const fn is_storage(self) -> bool {
        matches!(
            self,
            BuildingKind::Headquarters | BuildingKind::Warehouse | BuildingKind::Harbor
        )
    }

    #[inline]
    pub const fn is_mine(self) -> bool {
        matches!(
            self,
            BuildingKind::CoalMine
                | BuildingKind::IronMine
                | BuildingKind::GoldMine
                | BuildingKind::GraniteMine
        )
    }

    #[inline]
    pub const fn is_military(self) -> bool {
        matches!(
            self,
            BuildingKind::Barracks
                | BuildingKind::Guardhouse
                | BuildingKind::Watchtower
                | BuildingKind::Fortress
        )
    }

    /// Maximum soldier garrison for military buildings.
    pub const fn military_capacity(self) -> u8 {
        match self {
            BuildingKind::Barracks => 2,
            BuildingKind::Guardhouse => 3,
            BuildingKind::Watchtower => 6,
            BuildingKind::Fortress => 9,
            _ => 0,
        }
    }

    /// Construction duration in ticks after all materials have been delivered.
    pub const fn construction_ticks(self) -> u32 {
        match self.placement_class() {
            PlacementClass::Hut => 300,
            PlacementClass::House | PlacementClass::Mine | PlacementClass::Harbor => 500,
            PlacementClass::Castle => 750,
            PlacementClass::Any => 1,
        }
    }

    /// Exact mine food preference (`Brot` for coal, `Schinken` for iron, `Fisch` for
    /// gold, any food for granite, none for all other buildings).
    pub const fn mine_food_preference(self) -> MineFoodPreference {
        match self {
            BuildingKind::CoalMine => MineFoodPreference::Specific(Ware::Bread),
            BuildingKind::IronMine => MineFoodPreference::Specific(Ware::Ham),
            BuildingKind::GoldMine => MineFoodPreference::Specific(Ware::Fish),
            BuildingKind::GraniteMine => MineFoodPreference::Any,
            _ => MineFoodPreference::NotAMine,
        }
    }

    /// Starting resource deposit for extractors (trees/fish/game/stone/ore).
    pub const fn starting_deposit(self) -> u16 {
        match self {
            BuildingKind::Lumberjack => 40,
            BuildingKind::Quarry => 24,
            BuildingKind::Fisherman => 20,
            BuildingKind::Hunter => 12,
            BuildingKind::CoalMine
            | BuildingKind::IronMine
            | BuildingKind::GoldMine
            | BuildingKind::GraniteMine => 16,
            _ => 0,
        }
    }

    #[inline]
    pub const fn consumes_deposit(self) -> bool {
        matches!(
            self,
            BuildingKind::Lumberjack
                | BuildingKind::Quarry
                | BuildingKind::Fisherman
                | BuildingKind::Hunter
                | BuildingKind::CoalMine
                | BuildingKind::IronMine
                | BuildingKind::GoldMine
                | BuildingKind::GraniteMine
        )
    }

    /// Static recipe for all fixed-recipe buildings. Dynamic buildings
    /// (`Toolsmith`, `Smith`, `Shipyard`) return `None` and are handled by the economy.
    pub const fn static_recipe(self) -> Option<RecipeDef> {
        match self {
            BuildingKind::Lumberjack => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::Wood, 1)],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::Forester => Some(RecipeDef {
                inputs: &[],
                outputs: &[],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::Sawmill => Some(RecipeDef {
                inputs: &[(Ware::Wood, 1)],
                outputs: &[(Ware::Boards, 1)],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::Quarry => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::Granite, 1)],
                cycle_ticks: 1000,
                requires_food: false,
            }),
            BuildingKind::Fisherman => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::Fish, 1)],
                cycle_ticks: 2400,
                requires_food: false,
            }),
            BuildingKind::Hunter => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::Ham, 1)],
                cycle_ticks: 1800,
                requires_food: false,
            }),
            BuildingKind::Farm => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::Grain, 1)],
                cycle_ticks: 1800,
                requires_food: false,
            }),
            BuildingKind::Mill => Some(RecipeDef {
                inputs: &[(Ware::Grain, 1)],
                outputs: &[(Ware::Flour, 1)],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::Bakery => Some(RecipeDef {
                inputs: &[(Ware::Flour, 1), (Ware::Water, 1)],
                outputs: &[(Ware::Bread, 1)],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::PigFarm => Some(RecipeDef {
                inputs: &[(Ware::Grain, 1), (Ware::Water, 1)],
                outputs: &[(Ware::Pig, 1)],
                cycle_ticks: 1200,
                requires_food: false,
            }),
            BuildingKind::Slaughterhouse => Some(RecipeDef {
                inputs: &[(Ware::Pig, 1)],
                outputs: &[(Ware::Ham, 1)],
                cycle_ticks: 1200,
                requires_food: false,
            }),
            BuildingKind::Well => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::Water, 1)],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::Brewery => Some(RecipeDef {
                inputs: &[(Ware::Grain, 1), (Ware::Water, 1)],
                outputs: &[(Ware::Beer, 1)],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::DonkeyFarm => Some(RecipeDef {
                inputs: &[(Ware::Grain, 1), (Ware::Water, 1)],
                outputs: &[(Ware::Donkey, 1)],
                cycle_ticks: 1800,
                requires_food: false,
            }),
            BuildingKind::CoalMine => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::Coal, 1)],
                cycle_ticks: 900,
                requires_food: true,
            }),
            BuildingKind::IronMine => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::IronOre, 1)],
                cycle_ticks: 900,
                requires_food: true,
            }),
            BuildingKind::GoldMine => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::GoldOre, 1)],
                cycle_ticks: 900,
                requires_food: true,
            }),
            BuildingKind::GraniteMine => Some(RecipeDef {
                inputs: &[],
                outputs: &[(Ware::Granite, 1)],
                cycle_ticks: 900,
                requires_food: true,
            }),
            BuildingKind::IronSmelter => Some(RecipeDef {
                inputs: &[(Ware::IronOre, 1), (Ware::Coal, 1)],
                outputs: &[(Ware::Iron, 1)],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::Mint => Some(RecipeDef {
                inputs: &[(Ware::GoldOre, 1), (Ware::Coal, 1)],
                outputs: &[(Ware::GoldCoin, 1)],
                cycle_ticks: 900,
                requires_food: false,
            }),
            BuildingKind::Toolsmith
            | BuildingKind::Smith
            | BuildingKind::Shipyard
            | BuildingKind::Catapult
            | BuildingKind::Headquarters
            | BuildingKind::Warehouse
            | BuildingKind::Harbor
            | BuildingKind::Barracks
            | BuildingKind::Guardhouse
            | BuildingKind::Watchtower
            | BuildingKind::Fortress
            | BuildingKind::ScoutTower => None,
        }
    }
}

/// Required building site quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlacementClass {
    Any,
    Hut,
    House,
    Castle,
    Mine,
    Harbor,
}

/// Dynamic production options selectable in the shipyard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShipyardMode {
    Rowboats = 0,
    TransportShips = 1,
}

impl ShipyardMode {
    pub const fn recipe(self) -> RecipeDef {
        match self {
            ShipyardMode::Rowboats => RecipeDef {
                inputs: &[(Ware::Boards, 2)],
                outputs: &[(Ware::Rowboat, 1)],
                cycle_ticks: 900,
                requires_food: false,
            },
            ShipyardMode::TransportShips => RecipeDef {
                inputs: &[(Ware::Boards, 4)],
                outputs: &[(Ware::TransportShip, 1)],
                cycle_ticks: 1800,
                requires_food: false,
            },
        }
    }
}
