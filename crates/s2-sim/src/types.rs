//! Grundlegende Domaenentypen der Siedler-2-Simulation.

use serde::{Deserialize, Serialize};

pub type PlayerId = u8;
pub type FlagId = u32;
pub type RoadId = u32;
pub type BuildingId = u32;
pub type WareId = u32;
pub type WorkerId = u32;
pub type ShipId = u32;
pub type MessageId = u32;

/// Koordinate auf dem versetzten Sechseck-Raster (identisch zum Siedler-2-Gitter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TileCoord {
    pub x: u16,
    pub y: u16,
}

impl TileCoord {
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }
}

/// Sechs Nachbarrichtungen im Siedler-2-Sechseckgitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Direction {
    West = 0,
    NorthWest = 1,
    NorthEast = 2,
    East = 3,
    SouthEast = 4,
    SouthWest = 5,
}

impl Direction {
    pub const ALL: [Direction; 6] = [
        Direction::West,
        Direction::NorthWest,
        Direction::NorthEast,
        Direction::East,
        Direction::SouthEast,
        Direction::SouthWest,
    ];

    pub const fn opposite(self) -> Direction {
        match self {
            Direction::West => Direction::East,
            Direction::NorthWest => Direction::SouthEast,
            Direction::NorthEast => Direction::SouthWest,
            Direction::East => Direction::West,
            Direction::SouthEast => Direction::NorthWest,
            Direction::SouthWest => Direction::NorthEast,
        }
    }
}

/// Landschaftsthema (entspricht den 3 klassischen Klimazonen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandscapeTheme {
    Greenland,
    Wasteland,
    Winter,
}

/// Gelaendeart pro Knoten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terrain {
    Meadow,
    Savannah,
    Steppe,
    Desert,
    Mountain,
    MountainMeadow,
    Snow,
    Lava,
    Swamp,
    Water,
    Coast,
}

impl Terrain {
    pub const fn is_water(self) -> bool {
        matches!(self, Terrain::Water)
    }

    pub const fn is_passable_land(self) -> bool {
        !matches!(self, Terrain::Water | Terrain::Lava | Terrain::Swamp)
    }

    pub const fn is_mountain(self) -> bool {
        matches!(self, Terrain::Mountain)
    }

    pub const fn is_fertile(self) -> bool {
        matches!(self, Terrain::Meadow | Terrain::Savannah | Terrain::Steppe)
    }
}

/// Sichtbare Oberflaechenobjekte auf einem Feld.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapObject {
    None,
    /// Baum mit Wachstumsstufe (1 = Setzling, 2 = Jungbaum, 3 = Ausgewachsen).
    Tree {
        stage: u8,
    },
    /// Granitfelsen mit verbleibenden Abbaueinheiten (1..=6).
    Stone {
        remaining: u8,
    },
    /// Dekoratives Objekt (Busch, Blume), blockiert den Bau nicht dauerhaft.
    Decoration,
    /// Getreidefeld (1..=3).
    Wheat {
        stage: u8,
    },
}

/// Unterirdische Rohstoffart (durch Geologen erkundbar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    Water,
    Coal,
    IronOre,
    GoldOre,
    Granite,
    Fish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceDeposit {
    pub kind: ResourceKind,
    pub amount: u8,
    pub discovered: bool,
}

/// Klassifikation eines Bauplatzes (wie die Siedler-2-Bauhilfesymbole).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildSiteQuality {
    FlagOnly,
    Hut,
    House,
    Castle,
    Mine,
    Harbor,
}

impl BuildSiteQuality {
    pub const fn supports_size(self, size: BuildingSize) -> bool {
        matches!(
            (self, size),
            (
                BuildSiteQuality::Castle | BuildSiteQuality::Harbor,
                BuildingSize::Hut | BuildingSize::House | BuildingSize::Castle
            ) | (BuildSiteQuality::Harbor, BuildingSize::Harbor)
                | (
                    BuildSiteQuality::House,
                    BuildingSize::Hut | BuildingSize::House
                )
                | (BuildSiteQuality::Hut, BuildingSize::Hut)
                | (BuildSiteQuality::Mine, BuildingSize::Mine)
        )
    }
}

/// Konkreter Ablehnungsgrund bei unmoeglichem Bauplatz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildRejectionReason {
    OutOfBounds,
    NotOwnedTerritory,
    UnpassableTerrain,
    TooSteep,
    OccupiedByBuilding,
    OccupiedByFlag,
    OccupiedByRoad,
    BlockedByTree,
    BlockedByStone,
    FlagSpaceBlocked,
    SiteTooSmall,
    RequiresMountain,
    RequiresHarborSpot,
    HarborDisabledByScenario,
    BuildingLockedByScenario,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingSize {
    Hut,
    House,
    Castle,
    Mine,
    Harbor,
}

/// Alle klassischen Siedler-2-Gebaeudetypen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingKind {
    Headquarters,
    Storehouse,
    Harbor,
    // Holz & Stein
    Woodcutter,
    Forester,
    Sawmill,
    Quarry,
    // Nahrung & Wasser
    Well,
    Fisher,
    Hunter,
    Farm,
    Mill,
    Bakery,
    PigFarm,
    Slaughterhouse,
    Brewery,
    // Bergbau & Metall
    CoalMine,
    IronMine,
    GoldMine,
    GraniteMine,
    IronSmelter,
    Mint,
    Armory,
    Metalworks,
    // Schifffahrt & Sonderbauten
    Shipyard,
    LookoutTower,
    Catapult,
    // Militaer
    Barracks,
    Guardhouse,
    Watchtower,
    Fortress,
}

impl BuildingKind {
    pub const ALL: [BuildingKind; 31] = [
        BuildingKind::Headquarters,
        BuildingKind::Storehouse,
        BuildingKind::Harbor,
        BuildingKind::Woodcutter,
        BuildingKind::Forester,
        BuildingKind::Sawmill,
        BuildingKind::Quarry,
        BuildingKind::Well,
        BuildingKind::Fisher,
        BuildingKind::Hunter,
        BuildingKind::Farm,
        BuildingKind::Mill,
        BuildingKind::Bakery,
        BuildingKind::PigFarm,
        BuildingKind::Slaughterhouse,
        BuildingKind::Brewery,
        BuildingKind::CoalMine,
        BuildingKind::IronMine,
        BuildingKind::GoldMine,
        BuildingKind::GraniteMine,
        BuildingKind::IronSmelter,
        BuildingKind::Mint,
        BuildingKind::Armory,
        BuildingKind::Metalworks,
        BuildingKind::Shipyard,
        BuildingKind::LookoutTower,
        BuildingKind::Catapult,
        BuildingKind::Barracks,
        BuildingKind::Guardhouse,
        BuildingKind::Watchtower,
        BuildingKind::Fortress,
    ];

    pub const fn is_warehouse(self) -> bool {
        matches!(
            self,
            BuildingKind::Headquarters | BuildingKind::Storehouse | BuildingKind::Harbor
        )
    }

    pub const fn is_military(self) -> bool {
        matches!(
            self,
            BuildingKind::Barracks
                | BuildingKind::Guardhouse
                | BuildingKind::Watchtower
                | BuildingKind::Fortress
        )
    }

    pub const fn is_mine(self) -> bool {
        matches!(
            self,
            BuildingKind::CoalMine
                | BuildingKind::IronMine
                | BuildingKind::GoldMine
                | BuildingKind::GraniteMine
        )
    }
}

/// Alle Warenarten der Siedler-2-Wirtschaft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WareKind {
    Wood,
    Plank,
    Stone,
    Water,
    Grain,
    Flour,
    Bread,
    Fish,
    Meat,
    Pig,
    Beer,
    Coal,
    IronOre,
    IronBar,
    GoldOre,
    GoldCoin,
    Sword,
    Shield,
    Boat,
    // Werkzeuge
    Axe,
    Saw,
    Pickaxe,
    Shovel,
    Crucible,
    FishingRod,
    Scythe,
    Cleaver,
    RollingPin,
    Bow,
    Hammer,
    Tongs,
}

impl WareKind {
    pub const ALL: [WareKind; 31] = [
        WareKind::Wood,
        WareKind::Plank,
        WareKind::Stone,
        WareKind::Water,
        WareKind::Grain,
        WareKind::Flour,
        WareKind::Bread,
        WareKind::Fish,
        WareKind::Meat,
        WareKind::Pig,
        WareKind::Beer,
        WareKind::Coal,
        WareKind::IronOre,
        WareKind::IronBar,
        WareKind::GoldOre,
        WareKind::GoldCoin,
        WareKind::Sword,
        WareKind::Shield,
        WareKind::Boat,
        WareKind::Axe,
        WareKind::Saw,
        WareKind::Pickaxe,
        WareKind::Shovel,
        WareKind::Crucible,
        WareKind::FishingRod,
        WareKind::Scythe,
        WareKind::Cleaver,
        WareKind::RollingPin,
        WareKind::Bow,
        WareKind::Hammer,
        WareKind::Tongs,
    ];

    pub const fn is_food(self) -> bool {
        matches!(self, WareKind::Bread | WareKind::Fish | WareKind::Meat)
    }

    pub const fn is_tool(self) -> bool {
        matches!(
            self,
            WareKind::Axe
                | WareKind::Saw
                | WareKind::Pickaxe
                | WareKind::Shovel
                | WareKind::Crucible
                | WareKind::FishingRod
                | WareKind::Scythe
                | WareKind::Cleaver
                | WareKind::RollingPin
                | WareKind::Bow
                | WareKind::Hammer
                | WareKind::Tongs
        )
    }

    pub const fn display_de(self) -> &'static str {
        match self {
            WareKind::Wood => "Holzstamm",
            WareKind::Plank => "Brett",
            WareKind::Stone => "Stein",
            WareKind::Water => "Wasser",
            WareKind::Grain => "Getreide",
            WareKind::Flour => "Mehl",
            WareKind::Bread => "Brot",
            WareKind::Fish => "Fisch",
            WareKind::Meat => "Fleisch",
            WareKind::Pig => "Schwein",
            WareKind::Beer => "Bier",
            WareKind::Coal => "Kohle",
            WareKind::IronOre => "Eisenerz",
            WareKind::IronBar => "Eisen",
            WareKind::GoldOre => "Golderz",
            WareKind::GoldCoin => "Goldmuenze",
            WareKind::Sword => "Schwert",
            WareKind::Shield => "Schild",
            WareKind::Boat => "Boot",
            WareKind::Axe => "Axt",
            WareKind::Saw => "Saege",
            WareKind::Pickaxe => "Spitzhacke",
            WareKind::Shovel => "Schaufel",
            WareKind::Crucible => "Schmelztiegel",
            WareKind::FishingRod => "Angel",
            WareKind::Scythe => "Sense",
            WareKind::Cleaver => "Beil",
            WareKind::RollingPin => "Nudelholz",
            WareKind::Bow => "Bogen",
            WareKind::Hammer => "Hammer",
            WareKind::Tongs => "Zange",
        }
    }
}

/// Berufe der Siedler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerKind {
    Helper,
    Builder,
    Planer,
    Woodcutter,
    Forester,
    Carpenter,
    Stonemason,
    Fisher,
    Hunter,
    Farmer,
    Miller,
    Baker,
    PigBreeder,
    Butcher,
    Brewer,
    Miner,
    IronFounder,
    Minter,
    Armorer,
    Metalworker,
    Shipwright,
    Geologist,
    Scout,
    Donkey,
    SoldierPrivate,
    SoldierPrivateFirstClass,
    SoldierSergeant,
    SoldierOfficer,
    SoldierGeneral,
}

impl WorkerKind {
    pub const fn required_tool(self) -> Option<WareKind> {
        match self {
            WorkerKind::Builder => Some(WareKind::Hammer),
            WorkerKind::Planer => Some(WareKind::Shovel),
            WorkerKind::Woodcutter => Some(WareKind::Axe),
            WorkerKind::Forester => Some(WareKind::Shovel),
            WorkerKind::Carpenter => Some(WareKind::Saw),
            WorkerKind::Stonemason => Some(WareKind::Pickaxe),
            WorkerKind::Fisher => Some(WareKind::FishingRod),
            WorkerKind::Hunter => Some(WareKind::Bow),
            WorkerKind::Farmer => Some(WareKind::Scythe),
            WorkerKind::Baker => Some(WareKind::RollingPin),
            WorkerKind::Butcher => Some(WareKind::Cleaver),
            WorkerKind::Miner => Some(WareKind::Pickaxe),
            WorkerKind::IronFounder => Some(WareKind::Crucible),
            WorkerKind::Minter => Some(WareKind::Crucible),
            WorkerKind::Armorer => Some(WareKind::Hammer),
            WorkerKind::Metalworker => Some(WareKind::Tongs),
            WorkerKind::Shipwright => Some(WareKind::Hammer),
            WorkerKind::Geologist => Some(WareKind::Hammer),
            _ => None,
        }
    }

    pub const fn soldier_rank(self) -> Option<u8> {
        match self {
            WorkerKind::SoldierPrivate => Some(1),
            WorkerKind::SoldierPrivateFirstClass => Some(2),
            WorkerKind::SoldierSergeant => Some(3),
            WorkerKind::SoldierOfficer => Some(4),
            WorkerKind::SoldierGeneral => Some(5),
            _ => None,
        }
    }

    pub const fn promoted_soldier(self) -> Option<WorkerKind> {
        match self {
            WorkerKind::SoldierPrivate => Some(WorkerKind::SoldierPrivateFirstClass),
            WorkerKind::SoldierPrivateFirstClass => Some(WorkerKind::SoldierSergeant),
            WorkerKind::SoldierSergeant => Some(WorkerKind::SoldierOfficer),
            WorkerKind::SoldierOfficer => Some(WorkerKind::SoldierGeneral),
            _ => None,
        }
    }

    pub const fn is_soldier(self) -> bool {
        self.soldier_rank().is_some()
    }
}

/// Vier klassische Voelker aus Die Siedler II.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Faction {
    Romans,
    Vikings,
    Nubians,
    Japanese,
}

impl Faction {
    pub const ALL: [Faction; 4] = [
        Faction::Romans,
        Faction::Vikings,
        Faction::Nubians,
        Faction::Japanese,
    ];
}

/// Sichtbarkeitszustand pro Feld und Spieler (Fog of War).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum VisibilityState {
    Unexplored = 0,
    Explored = 1,
    Visible = 2,
}

/// Einlagerungsregel pro Lager und Ware/Arbeiter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoragePolicy {
    Accept,
    Block,
    Evict,
}

/// Diplomatische Beziehung zwischen zwei Spielern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiplomaticRelation {
    Allied,
    Enemy,
}

/// Siegbedingungen im freien Spiel oder Szenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VictoryCondition {
    ConquerAll,
    TerritoryPercent(u8),
    BuildTargetBuilding(BuildingKind),
    ReachPortal(TileCoord),
    ProduceWares { ware: WareKind, amount: u32 },
}

/// Meldung an den Spieler mit direktem Sprungziel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameMessage {
    pub id: MessageId,
    pub tick: u64,
    pub player: PlayerId,
    pub title: String,
    pub body: String,
    pub location: Option<TileCoord>,
    pub category: MessageCategory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageCategory {
    Info,
    Construction,
    LogisticsWarning,
    Geology,
    Military,
    Maritime,
    Scenario,
}

/// Grund fuer Produktions- oder Transportwartezeit (fuer transparente UI & Tests).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitReason {
    MissingWorker,
    MissingTool(WareKind),
    MissingInput(WareKind),
    MissingRoadConnection,
    NoNearbyResource,
    MineDepleted,
    OutputFlagFull,
    NoDestinationWarehouse,
    PausedByPlayer,
}

/// Spieler- oder KI-Befehl (identische Schnittstelle fuer Mensch und Computergegner).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlayerCommand {
    PlaceFlag {
        at: TileCoord,
    },
    RemoveFlag {
        flag_id: FlagId,
    },
    BuildRoad {
        from_flag: FlagId,
        steps: Vec<Direction>,
    },
    RemoveRoad {
        road_id: RoadId,
    },
    PlaceBuilding {
        kind: BuildingKind,
        at: TileCoord,
    },
    DemolishBuilding {
        building_id: BuildingId,
    },
    SetBuildingPaused {
        building_id: BuildingId,
        paused: bool,
    },
    SetWarehouseWarePolicy {
        building_id: BuildingId,
        ware: WareKind,
        policy: StoragePolicy,
    },
    SetWarehouseWorkerPolicy {
        building_id: BuildingId,
        worker: WorkerKind,
        policy: StoragePolicy,
    },
    SetTransportPriority {
        ware: WareKind,
        priority: u8,
    },
    SetDistributionWeight {
        ware: WareKind,
        building_kind: BuildingKind,
        weight: u8,
    },
    SetToolPriority {
        tool: WareKind,
        priority: u8,
    },
    DispatchGeologist {
        flag_id: FlagId,
    },
    DispatchScout {
        flag_id: FlagId,
    },
    LaunchExpedition {
        harbor_id: BuildingId,
        target_harbor_spot: TileCoord,
    },
    AttackBuilding {
        target_building: BuildingId,
        attacker_count: u8,
    },
    SetCoinsEnabled {
        building_id: BuildingId,
        enabled: bool,
    },
}

/// JSON-kompatible Serialisierung fuer `BTreeMap<(K1, K2), V>` (als sortierte Eintragsliste).
pub mod tuple_map_serde {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<K, V, S>(map: &BTreeMap<K, V>, serializer: S) -> Result<S::Ok, S::Error>
    where
        K: Serialize,
        V: Serialize,
        S: Serializer,
    {
        let entries: Vec<(&K, &V)> = map.iter().collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, K, V, D>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
    where
        K: Deserialize<'de> + Ord,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    {
        let entries: Vec<(K, V)> = Vec::deserialize(deserializer)?;
        Ok(entries.into_iter().collect())
    }
}

/// Eingeplanter Befehl mit fester kanonischer Sortierordnung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledCommand {
    pub tick: u64,
    pub sequence: u32,
    pub player: PlayerId,
    pub command: PlayerCommand,
}

impl ScheduledCommand {
    pub fn sort_key(&self) -> (u64, PlayerId, u32) {
        (self.tick, self.player, self.sequence)
    }
}
