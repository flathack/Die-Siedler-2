//! Waren, Traeger und Uebergaben zwischen Fahnen (Issues #12 & #18).
//!
//! Jede einzelne Ware in der Welt hat zu jedem Zeitpunkt einen eindeutigen Ort (`WareLocation`)
//! und optional ein reserviertes Ziel (`WareDestination`). Die Bilanzinvariante stellt sicher,
//! dass niemals Waren dupliziert werden oder spurlos verschwinden.

use crate::types::{
    BuildingId, Direction, FlagId, PlayerId, RoadId, ShipId, TileCoord, WaitReason, WareId,
    WareKind, WorkerId, WorkerKind,
};
use serde::{Deserialize, Serialize};

fn default_worker_facing() -> Direction {
    Direction::East
}

/// Eindeutiger Aufenthaltsort einer Ware.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "loc", rename_all = "snake_case")]
pub enum WareLocation {
    AtFlag { flag_id: FlagId },
    CarriedByWorker { worker_id: WorkerId },
    OnShip { ship_id: ShipId },
    StoredInWarehouse { building_id: BuildingId },
    DeliveredToBuilding { building_id: BuildingId },
    Consumed,
}

/// Reserviertes Ziel einer Ware.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "dest", rename_all = "snake_case")]
pub enum WareDestination {
    ConstructionSite {
        building_id: BuildingId,
    },
    ProductionInput {
        building_id: BuildingId,
    },
    Warehouse {
        building_id: BuildingId,
    },
    HarborExport {
        harbor_id: BuildingId,
        target_harbor: BuildingId,
    },
    MilitaryCoins {
        building_id: BuildingId,
    },
}

impl WareDestination {
    pub fn target_building(&self) -> BuildingId {
        match *self {
            WareDestination::ConstructionSite { building_id }
            | WareDestination::ProductionInput { building_id }
            | WareDestination::Warehouse { building_id }
            | WareDestination::MilitaryCoins { building_id } => building_id,
            WareDestination::HarborExport { harbor_id, .. } => harbor_id,
        }
    }
}

/// Eine konkrete Ware im Transportsystem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WareItem {
    pub id: WareId,
    pub owner: PlayerId,
    pub kind: WareKind,
    pub location: WareLocation,
    pub destination: Option<WareDestination>,
    /// Naechster geplanter Wegabschnitt (wird bei Wegabriss neu berechnet).
    pub next_road: Option<RoadId>,
    pub next_flag: Option<FlagId>,
    /// Sichtbarer Wartegrund fuer den Spieler (z. B. volle Fahne, unterbrochener Weg).
    pub wait_reason: Option<WaitReason>,
}

/// Sichtbare Aussenarbeits-Aktion eines Siedlers auf dem Gelaende (Issue #36).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldActionKind {
    ChopTree,
    PlantTree,
    ChipStone,
    PlowAndHarvestWheat,
    HuntWildlife,
    CastFishingRod,
}

/// Aktuelle Aufgabe eines Bewohners/Traegers/Arbeiters/Soldaten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "task", rename_all = "snake_case")]
pub enum WorkerTask {
    IdleAtWarehouse {
        warehouse_id: BuildingId,
    },
    WalkingToWorkplace {
        building_id: BuildingId,
        path: Vec<TileCoord>,
        step_index: usize,
        step_progress: u8,
    },
    WorkingAtBuilding {
        building_id: BuildingId,
    },
    /// Sichtbare Aussenarbeit: Siedler laeuft zum Zielfeld, arbeitet sichtbar und kehrt zurueck (#36).
    OutdoorFieldWork {
        building_id: BuildingId,
        action: FieldActionKind,
        home_coord: TileCoord,
        target_coord: TileCoord,
        path: Vec<TileCoord>,
        step_index: usize,
        step_progress: u8,
        /// 0 = Hinweg, 1 = Arbeit vor Ort, 2 = Rueckweg mit Ertrag.
        stage: u8,
        action_ticks_left: u8,
        carrying_output: Option<WareKind>,
    },
    /// Traeger (oder Esel / Ruderboot) betreut einen festen Wegabschnitt (#12, #37).
    CarrierOnRoad {
        road_id: RoadId,
        carrying: Option<WareId>,
        from_flag: FlagId,
        to_flag: FlagId,
        path_index: usize,
        step_progress: u8,
        returning_to_center: bool,
    },
    /// Geologe laeuft systematisch um die Fahne, klopft und steckt Rohstoffschilder (#38).
    GeologistSurveying {
        center_flag: FlagId,
        remaining_ticks: u32,
        target: TileCoord,
        #[serde(default)]
        waypoints: Vec<TileCoord>,
    },
    /// Spaeher patrouilliert sichtbar im unerforschten/feindlichen Grenzgebiet (#38).
    ScoutExploring {
        center_flag: FlagId,
        remaining_ticks: u32,
        target: TileCoord,
        #[serde(default)]
        waypoints: Vec<TileCoord>,
    },
    /// Soldat stationiert in einem Militaergebaeude.
    Garrisoned {
        building_id: BuildingId,
    },
    /// Soldat im sichtbaren 1v1-Duell vor einer Fahne (#39).
    DuelingAtFlag {
        duel_id: u32,
        target_building: BuildingId,
    },
    /// Soldat im Anmarsch auf ein feindliches Gebaeude.
    Attacking {
        source_building: BuildingId,
        target_building: BuildingId,
        path: Vec<TileCoord>,
        step_index: usize,
        step_progress: u8,
    },
    /// Soldat auf Rueckweg ins eigene Gebaeude/Lager.
    ReturningHome {
        target_building: BuildingId,
        path: Vec<TileCoord>,
        step_index: usize,
        step_progress: u8,
    },
    /// Rueckkehr eines freigesetzten Arbeiters zum Lager.
    ReturningToWarehouse {
        warehouse_id: BuildingId,
        path: Vec<TileCoord>,
        step_index: usize,
        step_progress: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worker {
    pub id: WorkerId,
    pub owner: PlayerId,
    pub kind: WorkerKind,
    pub coord: TileCoord,
    #[serde(default)]
    pub prev_coord: Option<TileCoord>,
    #[serde(default = "default_worker_facing")]
    pub facing: Direction,
    pub task: WorkerTask,
    pub hp: u8,
}

/// Bilanz-Schnappschuss fuer die strenge Warenerhaltungsinvariante (Issue #12).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WareBalance {
    pub initial_stock: u64,
    pub produced: u64,
    pub consumed: u64,
    pub in_warehouses: u64,
    pub on_flags: u64,
    pub carried: u64,
    pub on_ships: u64,
    pub in_buildings: u64,
}

impl WareBalance {
    pub fn total_existing(&self) -> u64 {
        self.in_warehouses + self.on_flags + self.carried + self.on_ships + self.in_buildings
    }

    pub fn expected_existing(&self) -> u64 {
        self.initial_stock + self.produced - self.consumed
    }

    pub fn is_balanced(&self) -> bool {
        self.total_existing() == self.expected_existing()
    }
}
