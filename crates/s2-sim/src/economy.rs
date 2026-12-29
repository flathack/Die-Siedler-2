//! Gebaeudedefinitionen, Produktionsketten, Lagerregeln und Wirtschaft (Issues #13, #14, #17, #18).

use crate::types::{
    BuildingId, BuildingKind, BuildingSize, FlagId, PlayerId, ResourceKind, StoragePolicy,
    TileCoord, WaitReason, WareKind, WorkerKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Gemeinsame, datengetriebene Definition eines Gebaeudetyps.
#[derive(Debug, Clone)]
pub struct BuildingSpec {
    pub kind: BuildingKind,
    pub name_de: &'static str,
    pub size: BuildingSize,
    pub cost_planks: u8,
    pub cost_stones: u8,
    pub build_work_ticks: u32,
    pub worker: Option<WorkerKind>,
    pub inputs: &'static [WareKind],
    /// Alternative Nahrungs-Eingaben fuer Minen (Brot, Fisch oder Fleisch).
    pub accepts_any_food: bool,
    pub output: Option<WareKind>,
    pub work_ticks: u32,
    pub territory_radius: u8,
    pub vision_radius: u8,
    pub max_soldiers: u8,
    pub required_resource: Option<ResourceKind>,
}

/// Liefert die vollstaendige Gebaeudespezifikation fuer alle 31 Siedler-2-Gebaeude.
pub const fn building_spec(kind: BuildingKind) -> BuildingSpec {
    match kind {
        BuildingKind::Headquarters => BuildingSpec {
            kind,
            name_de: "Hauptquartier",
            size: BuildingSize::Castle,
            cost_planks: 0,
            cost_stones: 0,
            build_work_ticks: 0,
            worker: None,
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 0,
            territory_radius: 10,
            vision_radius: 11,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Storehouse => BuildingSpec {
            kind,
            name_de: "Lagerhaus",
            size: BuildingSize::House,
            cost_planks: 4,
            cost_stones: 3,
            build_work_ticks: 100,
            worker: None,
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 0,
            territory_radius: 0,
            vision_radius: 5,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Harbor => BuildingSpec {
            kind,
            name_de: "Hafen",
            size: BuildingSize::Harbor,
            cost_planks: 4,
            cost_stones: 6,
            build_work_ticks: 120,
            worker: None,
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 0,
            territory_radius: 8,
            vision_radius: 9,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Woodcutter => BuildingSpec {
            kind,
            name_de: "Holzfaeller",
            size: BuildingSize::Hut,
            cost_planks: 2,
            cost_stones: 0,
            build_work_ticks: 40,
            worker: Some(WorkerKind::Woodcutter),
            inputs: &[],
            accepts_any_food: false,
            output: Some(WareKind::Wood),
            work_ticks: 45,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Forester => BuildingSpec {
            kind,
            name_de: "Forsthaus",
            size: BuildingSize::Hut,
            cost_planks: 2,
            cost_stones: 0,
            build_work_ticks: 40,
            worker: Some(WorkerKind::Forester),
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 55,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Sawmill => BuildingSpec {
            kind,
            name_de: "Saegewerk",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 60,
            worker: Some(WorkerKind::Carpenter),
            inputs: &[WareKind::Wood],
            accepts_any_food: false,
            output: Some(WareKind::Plank),
            work_ticks: 40,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Quarry => BuildingSpec {
            kind,
            name_de: "Steinbruch",
            size: BuildingSize::Hut,
            cost_planks: 2,
            cost_stones: 0,
            build_work_ticks: 40,
            worker: Some(WorkerKind::Stonemason),
            inputs: &[],
            accepts_any_food: false,
            output: Some(WareKind::Stone),
            work_ticks: 50,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Well => BuildingSpec {
            kind,
            name_de: "Brunnen",
            size: BuildingSize::Hut,
            cost_planks: 2,
            cost_stones: 0,
            build_work_ticks: 35,
            worker: Some(WorkerKind::Helper),
            inputs: &[],
            accepts_any_food: false,
            output: Some(WareKind::Water),
            work_ticks: 35,
            territory_radius: 0,
            vision_radius: 3,
            max_soldiers: 0,
            required_resource: Some(ResourceKind::Water),
        },
        BuildingKind::Fisher => BuildingSpec {
            kind,
            name_de: "Fischerhuette",
            size: BuildingSize::Hut,
            cost_planks: 2,
            cost_stones: 0,
            build_work_ticks: 40,
            worker: Some(WorkerKind::Fisher),
            inputs: &[],
            accepts_any_food: false,
            output: Some(WareKind::Fish),
            work_ticks: 50,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: Some(ResourceKind::Fish),
        },
        BuildingKind::Hunter => BuildingSpec {
            kind,
            name_de: "Jaegerhuette",
            size: BuildingSize::Hut,
            cost_planks: 2,
            cost_stones: 0,
            build_work_ticks: 40,
            worker: Some(WorkerKind::Hunter),
            inputs: &[],
            accepts_any_food: false,
            output: Some(WareKind::Meat),
            work_ticks: 55,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Farm => BuildingSpec {
            kind,
            name_de: "Bauernhof",
            size: BuildingSize::Castle,
            cost_planks: 3,
            cost_stones: 3,
            build_work_ticks: 80,
            worker: Some(WorkerKind::Farmer),
            inputs: &[],
            accepts_any_food: false,
            output: Some(WareKind::Grain),
            work_ticks: 60,
            territory_radius: 0,
            vision_radius: 5,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Mill => BuildingSpec {
            kind,
            name_de: "Muehle",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 65,
            worker: Some(WorkerKind::Miller),
            inputs: &[WareKind::Grain],
            accepts_any_food: false,
            output: Some(WareKind::Flour),
            work_ticks: 40,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Bakery => BuildingSpec {
            kind,
            name_de: "Baeckerei",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 65,
            worker: Some(WorkerKind::Baker),
            inputs: &[WareKind::Flour, WareKind::Water],
            accepts_any_food: false,
            output: Some(WareKind::Bread),
            work_ticks: 45,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::PigFarm => BuildingSpec {
            kind,
            name_de: "Schweinezucht",
            size: BuildingSize::Castle,
            cost_planks: 3,
            cost_stones: 3,
            build_work_ticks: 80,
            worker: Some(WorkerKind::PigBreeder),
            inputs: &[WareKind::Grain, WareKind::Water],
            accepts_any_food: false,
            output: Some(WareKind::Pig),
            work_ticks: 60,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::DonkeyBreeder => BuildingSpec {
            kind,
            name_de: "Eselzucht",
            size: BuildingSize::Castle,
            cost_planks: 3,
            cost_stones: 3,
            build_work_ticks: 80,
            worker: Some(WorkerKind::DonkeyBreeder),
            inputs: &[WareKind::Grain, WareKind::Water],
            accepts_any_food: false,
            output: None, // Zuechtet direkt WorkerKind::Donkey ins Lager!
            work_ticks: 70,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Slaughterhouse => BuildingSpec {
            kind,
            name_de: "Metzgerei",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 60,
            worker: Some(WorkerKind::Butcher),
            inputs: &[WareKind::Pig],
            accepts_any_food: false,
            output: Some(WareKind::Meat),
            work_ticks: 45,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Brewery => BuildingSpec {
            kind,
            name_de: "Brauerei",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 65,
            worker: Some(WorkerKind::Brewer),
            inputs: &[WareKind::Grain, WareKind::Water],
            accepts_any_food: false,
            output: Some(WareKind::Beer),
            work_ticks: 50,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::CoalMine => BuildingSpec {
            kind,
            name_de: "Kohlebergwerk",
            size: BuildingSize::Mine,
            cost_planks: 4,
            cost_stones: 0,
            build_work_ticks: 60,
            worker: Some(WorkerKind::Miner),
            inputs: &[],
            accepts_any_food: true,
            output: Some(WareKind::Coal),
            work_ticks: 50,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: Some(ResourceKind::Coal),
        },
        BuildingKind::IronMine => BuildingSpec {
            kind,
            name_de: "Eisenbergwerk",
            size: BuildingSize::Mine,
            cost_planks: 4,
            cost_stones: 0,
            build_work_ticks: 60,
            worker: Some(WorkerKind::Miner),
            inputs: &[],
            accepts_any_food: true,
            output: Some(WareKind::IronOre),
            work_ticks: 50,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: Some(ResourceKind::IronOre),
        },
        BuildingKind::GoldMine => BuildingSpec {
            kind,
            name_de: "Goldbergwerk",
            size: BuildingSize::Mine,
            cost_planks: 4,
            cost_stones: 0,
            build_work_ticks: 60,
            worker: Some(WorkerKind::Miner),
            inputs: &[],
            accepts_any_food: true,
            output: Some(WareKind::GoldOre),
            work_ticks: 55,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: Some(ResourceKind::GoldOre),
        },
        BuildingKind::GraniteMine => BuildingSpec {
            kind,
            name_de: "Granitbergwerk",
            size: BuildingSize::Mine,
            cost_planks: 4,
            cost_stones: 0,
            build_work_ticks: 60,
            worker: Some(WorkerKind::Miner),
            inputs: &[],
            accepts_any_food: true,
            output: Some(WareKind::Stone),
            work_ticks: 50,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: Some(ResourceKind::Granite),
        },
        BuildingKind::IronSmelter => BuildingSpec {
            kind,
            name_de: "Eisenschmelze",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 70,
            worker: Some(WorkerKind::IronFounder),
            inputs: &[WareKind::Coal, WareKind::IronOre],
            accepts_any_food: false,
            output: Some(WareKind::IronBar),
            work_ticks: 50,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Mint => BuildingSpec {
            kind,
            name_de: "Muenzpraegerei",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 70,
            worker: Some(WorkerKind::Minter),
            inputs: &[WareKind::Coal, WareKind::GoldOre],
            accepts_any_food: false,
            output: Some(WareKind::GoldCoin),
            work_ticks: 60,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Armory => BuildingSpec {
            kind,
            name_de: "Schlosserei / Waffenschmiede",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 70,
            worker: Some(WorkerKind::Armorer),
            inputs: &[WareKind::Coal, WareKind::IronBar],
            accepts_any_food: false,
            output: Some(WareKind::Sword), // wechselt mit Shield im Betrieb!
            work_ticks: 55,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Metalworks => BuildingSpec {
            kind,
            name_de: "Werkzeugschmiede",
            size: BuildingSize::House,
            cost_planks: 2,
            cost_stones: 2,
            build_work_ticks: 70,
            worker: Some(WorkerKind::Metalworker),
            inputs: &[WareKind::Plank, WareKind::IronBar],
            accepts_any_food: false,
            output: Some(WareKind::Pickaxe), // waehlt Werkzeug nach Prioritaet!
            work_ticks: 55,
            territory_radius: 0,
            vision_radius: 4,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Shipyard => BuildingSpec {
            kind,
            name_de: "Werft",
            size: BuildingSize::House,
            cost_planks: 4,
            cost_stones: 0,
            build_work_ticks: 70,
            worker: Some(WorkerKind::Shipwright),
            inputs: &[WareKind::Plank],
            accepts_any_food: false,
            output: Some(WareKind::Boat),
            work_ticks: 80,
            territory_radius: 0,
            vision_radius: 5,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::LookoutTower => BuildingSpec {
            kind,
            name_de: "Spaehturm",
            size: BuildingSize::Hut,
            cost_planks: 3,
            cost_stones: 2,
            build_work_ticks: 55,
            worker: Some(WorkerKind::Scout),
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 0,
            territory_radius: 0,
            vision_radius: 14,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Catapult => BuildingSpec {
            kind,
            name_de: "Katapult",
            size: BuildingSize::Castle,
            cost_planks: 4,
            cost_stones: 4,
            build_work_ticks: 90,
            worker: Some(WorkerKind::Helper),
            inputs: &[WareKind::Stone],
            accepts_any_food: false,
            output: None,
            work_ticks: 90,
            territory_radius: 0,
            vision_radius: 7,
            max_soldiers: 0,
            required_resource: None,
        },
        BuildingKind::Barracks => BuildingSpec {
            kind,
            name_de: "Baracke",
            size: BuildingSize::Hut,
            cost_planks: 2,
            cost_stones: 0,
            build_work_ticks: 50,
            worker: None,
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 0,
            territory_radius: 6,
            vision_radius: 8,
            max_soldiers: 2,
            required_resource: None,
        },
        BuildingKind::Guardhouse => BuildingSpec {
            kind,
            name_de: "Wachstube",
            size: BuildingSize::Hut,
            cost_planks: 0,
            cost_stones: 3,
            build_work_ticks: 60,
            worker: None,
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 0,
            territory_radius: 7,
            vision_radius: 9,
            max_soldiers: 3,
            required_resource: None,
        },
        BuildingKind::Watchtower => BuildingSpec {
            kind,
            name_de: "Wachturm",
            size: BuildingSize::House,
            cost_planks: 3,
            cost_stones: 5,
            build_work_ticks: 85,
            worker: None,
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 0,
            territory_radius: 9,
            vision_radius: 11,
            max_soldiers: 6,
            required_resource: None,
        },
        BuildingKind::Fortress => BuildingSpec {
            kind,
            name_de: "Festung",
            size: BuildingSize::Castle,
            cost_planks: 4,
            cost_stones: 7,
            build_work_ticks: 120,
            worker: None,
            inputs: &[],
            accepts_any_food: false,
            output: None,
            work_ticks: 0,
            territory_radius: 11,
            vision_radius: 13,
            max_soldiers: 9,
            required_resource: None,
        },
    }
}

/// Zustand eines Gebaeudes (Baustelle oder fertiger Betrieb).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingState {
    UnderConstruction {
        planks_needed: u8,
        stones_needed: u8,
        planks_delivered: u8,
        stones_delivered: u8,
        planks_in_transit: u8,
        stones_in_transit: u8,
        work_done: u32,
        work_total: u32,
        builder_assigned: Option<u32>,
    },
    Active {
        worker_assigned: Option<u32>,
        work_progress: u32,
        inputs_stored: BTreeMap<WareKind, u8>,
        inputs_in_transit: BTreeMap<WareKind, u8>,
        /// Fuer Waffenschmiede: abwechselnd Schwert/Schild.
        toggle_output: bool,
        paused: bool,
        wait_reason: Option<WaitReason>,
        /// Fuer Militaergebaeude: ob Goldmuenzen zur Befoerderung erlaubt sind.
        coins_enabled: bool,
        /// Stationierte Soldaten (WorkerIds).
        garrison: Vec<u32>,
        /// Wurde das Gebaeude jemals von einem Soldaten besetzt (Grenzerweiterung)?
        occupied_once: bool,
    },
}

/// Lagerdaten fuer HQ, Lagerhaus und Hafen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarehouseState {
    pub wares: BTreeMap<WareKind, u32>,
    pub workers: BTreeMap<WorkerKind, u32>,
    pub ware_policy: BTreeMap<WareKind, StoragePolicy>,
    pub worker_policy: BTreeMap<WorkerKind, StoragePolicy>,
}

impl WarehouseState {
    pub fn ware_policy_for(&self, ware: WareKind) -> StoragePolicy {
        self.ware_policy
            .get(&ware)
            .copied()
            .unwrap_or(StoragePolicy::Accept)
    }

    pub fn worker_policy_for(&self, worker: WorkerKind) -> StoragePolicy {
        self.worker_policy
            .get(&worker)
            .copied()
            .unwrap_or(StoragePolicy::Accept)
    }

    pub fn ware_count(&self, ware: WareKind) -> u32 {
        self.wares.get(&ware).copied().unwrap_or(0)
    }

    pub fn worker_count(&self, worker: WorkerKind) -> u32 {
        self.workers.get(&worker).copied().unwrap_or(0)
    }

    pub fn add_ware(&mut self, ware: WareKind, n: u32) {
        if n > 0 {
            *self.wares.entry(ware).or_insert(0) += n;
        }
    }

    pub fn take_ware(&mut self, ware: WareKind) -> bool {
        let entry = self.wares.entry(ware).or_insert(0);
        if *entry > 0 {
            *entry -= 1;
            true
        } else {
            false
        }
    }

    pub fn add_worker(&mut self, worker: WorkerKind, n: u32) {
        if n > 0 {
            *self.workers.entry(worker).or_insert(0) += n;
        }
    }

    pub fn take_worker(&mut self, worker: WorkerKind) -> bool {
        let entry = self.workers.entry(worker).or_insert(0);
        if *entry > 0 {
            *entry -= 1;
            true
        } else {
            false
        }
    }

    /// Standard-Startvorraete fuer ein neues Hauptquartier (ausreichend fuer Produktionsstart,
    /// aber begrenzt genug, dass fuer das letzte Demo-Gebaeude eigene Bretter gesaegt werden muessen).
    pub fn default_hq_stock() -> Self {
        let mut s = Self::default();
        // Baustoffe
        s.add_ware(WareKind::Wood, 6);
        s.add_ware(WareKind::Plank, 10);
        s.add_ware(WareKind::Stone, 12);
        // Nahrung & Rohstoffe
        s.add_ware(WareKind::Bread, 6);
        s.add_ware(WareKind::Fish, 4);
        s.add_ware(WareKind::Meat, 4);
        s.add_ware(WareKind::Water, 4);
        s.add_ware(WareKind::Grain, 4);
        s.add_ware(WareKind::Coal, 6);
        s.add_ware(WareKind::IronBar, 4);
        s.add_ware(WareKind::GoldCoin, 2);
        s.add_ware(WareKind::Sword, 2);
        s.add_ware(WareKind::Shield, 2);
        s.add_ware(WareKind::Beer, 2);
        // Werkzeuge fuer erste Berufe
        s.add_ware(WareKind::Axe, 3);
        s.add_ware(WareKind::Saw, 2);
        s.add_ware(WareKind::Pickaxe, 3);
        s.add_ware(WareKind::Shovel, 3);
        s.add_ware(WareKind::Hammer, 3);
        s.add_ware(WareKind::Scythe, 2);
        s.add_ware(WareKind::RollingPin, 1);
        s.add_ware(WareKind::FishingRod, 1);
        s.add_ware(WareKind::Bow, 1);
        s.add_ware(WareKind::Cleaver, 1);
        s.add_ware(WareKind::Crucible, 2);
        s.add_ware(WareKind::Tongs, 1);

        // Start-Bevoelkerung
        s.add_worker(WorkerKind::Helper, 30);
        s.add_worker(WorkerKind::Builder, 4);
        s.add_worker(WorkerKind::Planer, 2);
        s.add_worker(WorkerKind::Woodcutter, 2);
        s.add_worker(WorkerKind::Forester, 1);
        s.add_worker(WorkerKind::Carpenter, 1);
        s.add_worker(WorkerKind::Stonemason, 1);
        s.add_worker(WorkerKind::Geologist, 2);
        s.add_worker(WorkerKind::Scout, 1);
        s.add_worker(WorkerKind::SoldierPrivate, 6);
        s
    }

    /// Knapper Startbestand speziell fuer das vertikale Demo-Ziel (Issue #14):
    /// Genug fuer Holzfaeller (2), Forsthaus (2), Saegewerk (2) = 6 Bretter,
    /// aber fuer ein weiteres Gebaeude (z. B. Steinbruch/Baracke) muss mindestens 1 neues Brett gesaegt werden!
    pub fn vertical_slice_demo_stock() -> Self {
        let mut s = Self::default_hq_stock();
        s.wares.insert(WareKind::Wood, 0);
        s.wares.insert(WareKind::Plank, 7);
        s.wares.insert(WareKind::Stone, 6);
        s
    }
}

/// Ein platziertes Gebaeude in der Welt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Building {
    pub id: BuildingId,
    pub owner: PlayerId,
    pub kind: BuildingKind,
    pub coord: TileCoord,
    pub flag_id: FlagId,
    pub state: BuildingState,
    pub warehouse: Option<WarehouseState>,
}

/// Spielerweite Wirtschafts- und Prioritaetseinstellungen (Issue #18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EconomySettings {
    /// Transportprioritaet pro Ware (0..=10, hoeher = wichtiger).
    pub transport_priority: BTreeMap<WareKind, u8>,
    /// Verteilungsgewicht pro (Ware, Gebaeudetyp) (0..=10).
    #[serde(with = "crate::types::tuple_map_serde")]
    pub distribution_weights: BTreeMap<(WareKind, BuildingKind), u8>,
    /// Werkzeugbau-Prioritaeten fuer die Werkzeugschmiede (0..=10).
    pub tool_priority: BTreeMap<WareKind, u8>,
    /// Round-Robin-Zaehler fuer faire Verteilung nach Gewicht.
    pub distribution_cursor: BTreeMap<WareKind, u32>,
}

impl Default for EconomySettings {
    fn default() -> Self {
        let mut transport_priority = BTreeMap::new();
        for w in WareKind::ALL {
            let p = match w {
                WareKind::GoldCoin => 9,
                WareKind::Sword | WareKind::Shield => 8,
                WareKind::Plank | WareKind::Stone => 7,
                WareKind::Bread | WareKind::Fish | WareKind::Meat => 6,
                WareKind::Coal | WareKind::IronBar => 6,
                _ => 5,
            };
            transport_priority.insert(w, p);
        }

        let mut tool_priority = BTreeMap::new();
        for w in WareKind::ALL {
            if w.is_tool() {
                tool_priority.insert(w, 5);
            }
        }
        tool_priority.insert(WareKind::Pickaxe, 7);
        tool_priority.insert(WareKind::Axe, 6);

        let mut distribution_weights = BTreeMap::new();
        // Originale Siedler-2-Nahrungspraeferenzen je Bergwerk (#38):
        // Kohle -> Brot, Eisen -> Fleisch, Gold -> Fisch, Granit -> ausgewogen
        distribution_weights.insert((WareKind::Bread, BuildingKind::CoalMine), 8);
        distribution_weights.insert((WareKind::Fish, BuildingKind::CoalMine), 4);
        distribution_weights.insert((WareKind::Meat, BuildingKind::CoalMine), 4);
        distribution_weights.insert((WareKind::Meat, BuildingKind::IronMine), 8);
        distribution_weights.insert((WareKind::Bread, BuildingKind::IronMine), 4);
        distribution_weights.insert((WareKind::Fish, BuildingKind::IronMine), 4);
        distribution_weights.insert((WareKind::Fish, BuildingKind::GoldMine), 8);
        distribution_weights.insert((WareKind::Bread, BuildingKind::GoldMine), 4);
        distribution_weights.insert((WareKind::Meat, BuildingKind::GoldMine), 4);
        distribution_weights.insert((WareKind::Bread, BuildingKind::GraniteMine), 5);
        distribution_weights.insert((WareKind::Fish, BuildingKind::GraniteMine), 5);
        distribution_weights.insert((WareKind::Meat, BuildingKind::GraniteMine), 5);
        distribution_weights.insert((WareKind::Coal, BuildingKind::IronSmelter), 6);
        distribution_weights.insert((WareKind::Coal, BuildingKind::Armory), 6);
        distribution_weights.insert((WareKind::Coal, BuildingKind::Mint), 5);
        distribution_weights.insert((WareKind::IronBar, BuildingKind::Armory), 6);
        distribution_weights.insert((WareKind::IronBar, BuildingKind::Metalworks), 5);

        Self {
            transport_priority,
            distribution_weights,
            tool_priority,
            distribution_cursor: BTreeMap::new(),
        }
    }
}

impl EconomySettings {
    pub fn transport_prio(&self, ware: WareKind) -> u8 {
        self.transport_priority.get(&ware).copied().unwrap_or(5)
    }

    pub fn distribution_weight(&self, ware: WareKind, target: BuildingKind) -> u8 {
        self.distribution_weights
            .get(&(ware, target))
            .copied()
            .unwrap_or(5)
    }

    /// Waehlt das Werkzeug mit der hoechsten Prioritaet > 0 (deterministisch nach WareKind bei Gleichstand).
    pub fn next_tool_to_forge(&self) -> Option<WareKind> {
        self.tool_priority
            .iter()
            .filter(|&(&w, &p)| w.is_tool() && p > 0)
            .max_by(|&(&wa, &pa), &(&wb, &pb)| pa.cmp(&pb).then_with(|| wb.cmp(&wa)))
            .map(|(&w, _)| w)
    }
}
