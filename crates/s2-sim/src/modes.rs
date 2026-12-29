//! Game modes for Settlers II Gold: Roman & World campaigns, free play with up
//! to 7 parties, alliances, victory conditions, game speed, save/load, replay
//! and the in-game map editor with `.WLD` import/export validation (#73).

use crate::building::BuildingKind;
use crate::hash::CanonicalHasher;
use crate::hex::HexNode;
use crate::sites::recompute_all_sites;
use crate::ware::Ware;
use crate::world::{BiomeKind, Nation, SimCommand, SimWorld};
use s2_formats::{LandscapeType, UndergroundResource, WldArea, WldBlocks, WldMap};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Campaigns
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CampaignKind {
    Roman = 0,
    World = 1,
}

impl CampaignKind {
    pub const ALL: [CampaignKind; 2] = [CampaignKind::Roman, CampaignKind::World];

    pub const fn name_de(self) -> &'static str {
        match self {
            CampaignKind::Roman => "Römer-Kampagne",
            CampaignKind::World => "Weltkampagne",
        }
    }

    pub const fn mission_count(self) -> u8 {
        match self {
            CampaignKind::Roman => 10,
            CampaignKind::World => 9,
        }
    }

    pub const fn missions(self) -> &'static [MissionDef] {
        match self {
            CampaignKind::Roman => &ROMAN_MISSIONS,
            CampaignKind::World => &WORLD_MISSIONS,
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Objective {
    BuildBuilding(BuildingKind, u8),
    ProduceWare(Ware, u32),
    ControlTiles(u32),
    DefeatPlayer(u8),
    OwnSoldiers(u8),
    ExploreTiles(u32),
}

impl Objective {
    pub const fn description(self) -> &'static str {
        match self {
            Objective::BuildBuilding(BuildingKind::Barracks, _) => "Errichte eine Baracke",
            Objective::BuildBuilding(BuildingKind::Harbor, _) => "Errichte einen Hafen",
            Objective::BuildBuilding(BuildingKind::Sawmill, _) => "Errichte ein Sägewerk",
            Objective::BuildBuilding(BuildingKind::Farm, _) => "Errichte einen Bauernhof",
            Objective::BuildBuilding(BuildingKind::Smith, _) => "Errichte eine Waffenschmiede",
            Objective::BuildBuilding(BuildingKind::Toolsmith, _) => "Errichte eine Schlosserei",
            Objective::BuildBuilding(BuildingKind::Mint, _) => "Errichte eine Münzpräge",
            Objective::BuildBuilding(_, _) => "Errichte das Zielgebäude",
            Objective::ProduceWare(Ware::Bread, _) => "Produziere Brot für die Minen",
            Objective::ProduceWare(Ware::Boards, _) => "Produziere ausreichend Bretter",
            Objective::ProduceWare(Ware::Sword, _) => "Schmiede Schwerter für deine Armee",
            Objective::ProduceWare(_, _) => "Erreiche das Produktionsziel",
            Objective::ControlTiles(_) => "Sichere dir Gebietshoheit über genügend Land",
            Objective::DefeatPlayer(_) => "Besiege den feindlichen Gegner",
            Objective::OwnSoldiers(_) => "Halte genügend Soldaten in deinen Militärgebäuden",
            Objective::ExploreTiles(_) => "Erkunde genügend Kartenkacheln",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MissionDef {
    pub campaign: CampaignKind,
    pub chapter: u8,
    pub title: &'static str,
    pub briefing: &'static str,
    pub seed: u64,
    pub objective: Objective,
    pub enemy: bool,
    pub width: u16,
    pub height: u16,
}

const fn mission(
    campaign: CampaignKind,
    chapter: u8,
    title: &'static str,
    briefing: &'static str,
    seed: u64,
    objective: Objective,
    enemy: bool,
) -> MissionDef {
    MissionDef {
        campaign,
        chapter,
        title,
        briefing,
        seed,
        objective,
        enemy,
        width: 64,
        height: 64,
    }
}

pub const ROMAN_MISSIONS: [MissionDef; 10] = [
    mission(
        CampaignKind::Roman,
        0,
        "Kapitel 1: Ankunft in der neuen Welt",
        "Gründe eine bescheidene Siedlung und errichte ein Sägewerk, um Bauholz zu gewinnen.",
        0x5231_0001,
        Objective::BuildBuilding(BuildingKind::Sawmill, 1),
        false,
    ),
    mission(
        CampaignKind::Roman,
        1,
        "Kapitel 2: Brot und Wasser",
        "Versorge deine Siedler mit Getreide und errichte einen Bauernhof.",
        0x5231_0002,
        Objective::BuildBuilding(BuildingKind::Farm, 1),
        false,
    ),
    mission(
        CampaignKind::Roman,
        2,
        "Kapitel 3: Die erste Wacht",
        "Sichere dein Land mit einer Baracke gegen umherstreifende Feinde.",
        0x5231_0003,
        Objective::BuildBuilding(BuildingKind::Barracks, 1),
        true,
    ),
    mission(
        CampaignKind::Roman,
        3,
        "Kapitel 4: Werkzeug und Handwerk",
        "Errichte eine Schlosserei und rüste deine Handwerker aus.",
        0x5231_0004,
        Objective::BuildBuilding(BuildingKind::Toolsmith, 1),
        false,
    ),
    mission(
        CampaignKind::Roman,
        4,
        "Kapitel 5: Der Berg ruft",
        "Sichere Gebietshoheit über die Hügel und Berge der Insel.",
        0x5231_0005,
        Objective::ControlTiles(120),
        true,
    ),
    mission(
        CampaignKind::Roman,
        5,
        "Kapitel 6: Schmiedefeuer",
        "Errichte eine Waffenschmiede für Schwerter und Schilde.",
        0x5231_0006,
        Objective::BuildBuilding(BuildingKind::Smith, 1),
        true,
    ),
    mission(
        CampaignKind::Roman,
        6,
        "Kapitel 7: Goldene Zeiten",
        "Errichte eine Münzpräge und präge Goldmünzen für Beförderungen.",
        0x5231_0007,
        Objective::BuildBuilding(BuildingKind::Mint, 1),
        false,
    ),
    mission(
        CampaignKind::Roman,
        7,
        "Kapitel 8: Kundschafter der Küste",
        "Erkunde weite Teile der unbekannten Insel und finde einen Hafenplatz.",
        0x5231_0008,
        Objective::ExploreTiles(400),
        false,
    ),
    mission(
        CampaignKind::Roman,
        8,
        "Kapitel 9: Über die See",
        "Errichte einen Hafen für künftige Expeditionen.",
        0x5231_0009,
        Objective::BuildBuilding(BuildingKind::Harbor, 1),
        true,
    ),
    mission(
        CampaignKind::Roman,
        9,
        "Kapitel 10: Herrschaft Roms",
        "Besiege den letzten Widersacher und sichere die Vorherrschaft.",
        0x5231_000A,
        Objective::DefeatPlayer(1),
        true,
    ),
];

pub const WORLD_MISSIONS: [MissionDef; 9] = [
    mission(
        CampaignKind::World,
        0,
        "Kontinent 1: Europa – Aufbruch",
        "Errichte ein Sägewerk als Grundstein deines Reiches.",
        0x574F_0001,
        Objective::BuildBuilding(BuildingKind::Sawmill, 1),
        false,
    ),
    mission(
        CampaignKind::World,
        1,
        "Kontinent 2: Afrika – Kornkammer",
        "Baue einen Bauernhof und produziere Nahrung.",
        0x574F_0002,
        Objective::BuildBuilding(BuildingKind::Farm, 1),
        false,
    ),
    mission(
        CampaignKind::World,
        2,
        "Kontinent 3: Asien – Handwerk",
        "Gründe eine Schlosserei für Werkzeuge.",
        0x574F_0003,
        Objective::BuildBuilding(BuildingKind::Toolsmith, 1),
        false,
    ),
    mission(
        CampaignKind::World,
        3,
        "Kontinent 4: Amerika – Weite Wälder",
        "Produziere Bretter für den Ausbau deiner Siedlung.",
        0x574F_0004,
        Objective::ProduceWare(Ware::Boards, 5),
        false,
    ),
    mission(
        CampaignKind::World,
        4,
        "Kontinent 5: Ozeanien – Seefahrer",
        "Erkunde die Küsten und finde einen Hafen.",
        0x574F_0005,
        Objective::ExploreTiles(350),
        false,
    ),
    mission(
        CampaignKind::World,
        5,
        "Kontinent 6: Wüste – Goldene Dünen",
        "Errichte eine Münzpräge.",
        0x574F_0006,
        Objective::BuildBuilding(BuildingKind::Mint, 1),
        false,
    ),
    mission(
        CampaignKind::World,
        6,
        "Kontinent 7: Nordland – Wacht",
        "Sichere dein Reich mit einer Baracke.",
        0x574F_0007,
        Objective::BuildBuilding(BuildingKind::Barracks, 1),
        true,
    ),
    mission(
        CampaignKind::World,
        7,
        "Kontinent 8: Inselwelt – Vorherrschaft",
        "Kontrolliere genügend Landkacheln.",
        0x574F_0008,
        Objective::ControlTiles(100),
        true,
    ),
    mission(
        CampaignKind::World,
        8,
        "Kontinent 9: Finale – Weltreich",
        "Besiege deinen Rivalen und vollende die Weltkampagne.",
        0x574F_0009,
        Objective::DefeatPlayer(1),
        true,
    ),
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CampaignProgress {
    /// Bitmask of completed missions per campaign (`[Roman, World]`).
    pub completed: [u16; 2],
}

impl CampaignProgress {
    pub fn is_unlocked(&self, kind: CampaignKind, chapter: u8) -> bool {
        if chapter == 0 {
            return true;
        }
        if chapter >= kind.mission_count() {
            return false;
        }
        (self.completed[kind.index()] & (1 << (chapter - 1))) != 0
    }

    pub fn is_completed(&self, kind: CampaignKind, chapter: u8) -> bool {
        chapter < kind.mission_count() && (self.completed[kind.index()] & (1 << chapter)) != 0
    }

    /// Evaluates objectives and marks the chapter completed if satisfied.
    pub fn try_complete(&mut self, world: &SimWorld, kind: CampaignKind, chapter: u8) -> bool {
        if !self.is_unlocked(kind, chapter) || chapter >= kind.mission_count() {
            return false;
        }
        let def = &kind.missions()[chapter as usize];
        if !objective_met(world, def.objective) {
            return false;
        }
        self.completed[kind.index()] |= 1 << chapter;
        true
    }

    pub fn unlocked_count(&self, kind: CampaignKind) -> u8 {
        (0..kind.mission_count())
            .filter(|&c| self.is_unlocked(kind, c))
            .count() as u8
    }
}

pub fn objective_met(world: &SimWorld, objective: Objective) -> bool {
    match objective {
        Objective::BuildBuilding(kind, count) => {
            world
                .economy
                .buildings
                .iter()
                .filter(|b| b.player == 0 && b.kind == kind && b.built)
                .count() as u8
                >= count
        }
        Objective::ProduceWare(ware, amount) => {
            let produced = world.economy.player_produced(0, ware);
            let stored = world.economy.total_ware_in_storages(0, ware);
            produced + stored >= amount
        }
        Objective::ControlTiles(amount) => {
            world
                .territory_owner
                .iter()
                .filter(|o| **o == Some(0))
                .count() as u32
                >= amount
        }
        Objective::DefeatPlayer(player) => {
            world
                .military
                .defeated
                .get(player as usize)
                .copied()
                .unwrap_or(false)
                || (world.economy.player(player).is_some()
                    && !world
                        .economy
                        .buildings
                        .iter()
                        .any(|b| b.player == player && b.kind == BuildingKind::Headquarters))
        }
        Objective::OwnSoldiers(count) => {
            world
                .economy
                .buildings
                .iter()
                .filter(|b| b.player == 0 && b.kind.is_military())
                .map(|b| b.soldiers as u32)
                .sum::<u32>()
                >= count as u32
        }
        Objective::ExploreTiles(amount) => world.outdoor.explored_count() >= amount,
    }
}

/// Starts a standalone campaign mission world with HQ, starter stock, an
/// optional enemy HQ and active subsystems for the mission objective.
pub fn start_campaign_mission(kind: CampaignKind, chapter: u8) -> Option<(SimWorld, MissionDef)> {
    let def = *kind.missions().get(chapter as usize)?;
    let mut world = SimWorld::generate_standalone_island(def.width, def.height, def.seed);
    world.economy = crate::economy::Economy::new();
    let p0 = world.economy.add_player(Nation::Romans);
    let p0_hq = world
        .hq_nodes
        .iter()
        .find(|&&(pid, _, _)| pid == 0)
        .map(|&(_, _, n)| n)
        .unwrap_or(HexNode::new(def.width / 3, def.height / 2));
    let hq0 = world.economy.spawn_headquarters(p0, p0_hq);
    world.economy.seed_demo_stock(p0, hq0);
    if def.enemy {
        let p1 = world.economy.add_player(Nation::Vikings);
        let p1_hq = world
            .hq_nodes
            .iter()
            .find(|&&(pid, _, _)| pid == 1)
            .map(|&(_, _, n)| n)
            .unwrap_or(HexNode::new((def.width * 2) / 3, def.height / 2));
        world.economy.spawn_headquarters(p1, p1_hq);
    }
    world.military = crate::military::MilitaryState::new_for_world(def.width, def.height);
    world
        .military
        .ensure_players(world.economy.players.len().max(2), def.width, def.height);
    world.outdoor = crate::outdoor::OutdoorState::new_for_world(def.width, def.height);
    crate::military::step_military_tick(&mut world);
    Some((world, def))
}

// ---------------------------------------------------------------------------
// Free play, alliances, victory conditions, speed
// ---------------------------------------------------------------------------

pub const MAX_PLAYERS: usize = 7;
pub const NATIONS: [Nation; 4] = [
    Nation::Romans,
    Nation::Vikings,
    Nation::Nubians,
    Nation::Asians,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VictoryCondition {
    Domination,
    TerritoryShare(u8),
    EconomyGoal(Ware, u32),
}

impl VictoryCondition {
    pub const fn name_de(self) -> &'static str {
        match self {
            VictoryCondition::Domination => "Alleinherrschaft",
            VictoryCondition::TerritoryShare(_) => "Gebietsanteil",
            VictoryCondition::EconomyGoal(_, _) => "Wirtschaftsziel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameSpeed {
    Paused = 0,
    Half = 1,
    Normal = 2,
    Double = 4,
    Quad = 8,
    Octuple = 16,
}

impl GameSpeed {
    pub const ALL: [GameSpeed; 6] = [
        GameSpeed::Paused,
        GameSpeed::Half,
        GameSpeed::Normal,
        GameSpeed::Double,
        GameSpeed::Quad,
        GameSpeed::Octuple,
    ];

    pub const fn multiplier_permille(self) -> u32 {
        match self {
            GameSpeed::Paused => 0,
            GameSpeed::Half => 500,
            GameSpeed::Normal => 1000,
            GameSpeed::Double => 2000,
            GameSpeed::Quad => 4000,
            GameSpeed::Octuple => 8000,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            GameSpeed::Paused => "Pause",
            GameSpeed::Half => "0.5x",
            GameSpeed::Normal => "1x",
            GameSpeed::Double => "2x",
            GameSpeed::Quad => "4x",
            GameSpeed::Octuple => "8x",
        }
    }

    pub fn ticks_for(self, base_ticks: u32) -> u32 {
        ((base_ticks as u64 * self.multiplier_permille() as u64) / 1000) as u32
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSlot {
    pub player: u8,
    pub nation: Nation,
    pub is_ai: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchConfig {
    pub players: Vec<PlayerSlot>,
    pub victory: VictoryCondition,
    pub speed: GameSpeed,
}

impl MatchConfig {
    /// Creates a standard free-play setup with 2..=7 players cycling the 4 nations.
    pub fn free_play(player_count: u8) -> Result<Self, &'static str> {
        if !(2..=7).contains(&player_count) {
            return Err("Freies Spiel erlaubt 2 bis 7 Parteien");
        }
        let players = (0..player_count)
            .map(|p| PlayerSlot {
                player: p,
                nation: NATIONS[(p as usize) % NATIONS.len()],
                is_ai: p != 0,
            })
            .collect();
        Ok(Self {
            players,
            victory: VictoryCondition::Domination,
            speed: GameSpeed::Normal,
        })
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.players.is_empty() || self.players.len() > MAX_PLAYERS {
            return Err("Ungültige Parteienanzahl (1..=7)");
        }
        let mut seen = [false; MAX_PLAYERS];
        for p in &self.players {
            if p.player as usize >= MAX_PLAYERS || seen[p.player as usize] {
                return Err("Doppelte oder ungültige Spieler-ID");
            }
            seen[p.player as usize] = true;
        }
        match self.victory {
            VictoryCondition::TerritoryShare(pct) if pct == 0 || pct > 100 => {
                Err("Gebietsanteil muss zwischen 1 und 100 % liegen")
            }
            VictoryCondition::EconomyGoal(_, 0) => Err("Wirtschaftsziel muss größer als 0 sein"),
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AllianceTable {
    /// Symmetric bitmask per player (`allied[a] & (1 << b)`).
    pub allied: [u8; MAX_PLAYERS],
}

impl AllianceTable {
    pub fn set(&mut self, a: u8, b: u8, allied: bool) -> Result<(), &'static str> {
        if a == b || a as usize >= MAX_PLAYERS || b as usize >= MAX_PLAYERS {
            return Err("Ungültige Bündnispartner");
        }
        if allied {
            self.allied[a as usize] |= 1 << b;
            self.allied[b as usize] |= 1 << a;
        } else {
            self.allied[a as usize] &= !(1 << b);
            self.allied[b as usize] &= !(1 << a);
        }
        Ok(())
    }

    pub fn are_allied(&self, a: u8, b: u8) -> bool {
        a != b
            && (a as usize) < MAX_PLAYERS
            && (b as usize) < MAX_PLAYERS
            && (self.allied[a as usize] & (1 << b)) != 0
    }

    pub fn can_attack(&self, attacker: u8, target: u8) -> bool {
        attacker != target && !self.are_allied(attacker, target)
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_bytes(&self.allied);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreePlayState {
    pub config: MatchConfig,
    pub alliances: AllianceTable,
    pub winner: Option<u8>,
    pub victory_text: String,
}

impl FreePlayState {
    pub fn new(config: MatchConfig) -> Result<Self, &'static str> {
        config.validate()?;
        Ok(Self {
            config,
            alliances: AllianceTable::default(),
            winner: None,
            victory_text: String::new(),
        })
    }

    pub fn set_speed(&mut self, speed: GameSpeed) {
        self.config.speed = speed;
    }

    pub fn set_alliance(&mut self, a: u8, b: u8, allied: bool) -> Result<(), &'static str> {
        if !self.config.players.iter().any(|p| p.player == a)
            || !self.config.players.iter().any(|p| p.player == b)
        {
            return Err("Spieler nicht in dieser Partie");
        }
        self.alliances.set(a, b, allied)
    }

    fn player_alive(&self, world: &SimWorld, player: u8) -> bool {
        if world
            .military
            .defeated
            .get(player as usize)
            .copied()
            .unwrap_or(false)
        {
            return false;
        }
        if world.economy.player(player).is_some() {
            return world
                .economy
                .buildings
                .iter()
                .any(|b| b.player == player && b.kind == BuildingKind::Headquarters);
        }
        true
    }

    /// Checks the configured victory condition deterministically.
    pub fn check_victory(&mut self, world: &SimWorld) -> Option<u8> {
        if self.winner.is_some() {
            return self.winner;
        }
        let players: Vec<u8> = self.config.players.iter().map(|p| p.player).collect();
        let mut winner = None;
        match self.config.victory {
            VictoryCondition::Domination => {
                let alive: Vec<u8> = players
                    .iter()
                    .copied()
                    .filter(|&p| self.player_alive(world, p))
                    .collect();
                if alive.len() == 1 {
                    winner = Some(alive[0]);
                }
            }
            VictoryCondition::TerritoryShare(pct) => {
                let total = world.territory_owner.iter().filter(|o| o.is_some()).count();
                if total > 0 {
                    for &p in &players {
                        let owned = world
                            .territory_owner
                            .iter()
                            .filter(|o| **o == Some(p))
                            .count();
                        if owned * 100 >= total * pct as usize {
                            winner = Some(p);
                            break;
                        }
                    }
                }
            }
            VictoryCondition::EconomyGoal(ware, amount) => {
                for &p in &players {
                    let produced = world.economy.player_produced(p, ware);
                    let stored = world.economy.total_ware_in_storages(p, ware);
                    if produced + stored >= amount {
                        winner = Some(p);
                        break;
                    }
                }
            }
        }
        if let Some(w) = winner {
            self.winner = Some(w);
            self.victory_text = format!(
                "Spieler {} gewinnt durch {}",
                w + 1,
                self.config.victory.name_de()
            );
        }
        winner
    }
}

// ---------------------------------------------------------------------------
// Save / Load / Replay
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameArchive {
    pub version: u32,
    pub world: SimWorld,
    pub campaign: CampaignProgress,
    pub free_play: Option<FreePlayState>,
}

impl GameArchive {
    pub fn new(
        world: SimWorld,
        campaign: CampaignProgress,
        free_play: Option<FreePlayState>,
    ) -> Self {
        Self {
            version: 1,
            world,
            campaign,
            free_play,
        }
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|e| e.to_string())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let archive: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if archive.version != 1 {
            return Err(format!(
                "Nicht unterstützte Spielstand-Version {}",
                archive.version
            ));
        }
        Ok(archive)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayEvent {
    pub tick: u64,
    pub command: SimCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayLog {
    pub width: u16,
    pub height: u16,
    pub seed: u64,
    pub total_ticks: u64,
    pub events: Vec<ReplayEvent>,
}

impl ReplayLog {
    pub fn new(width: u16, height: u16, seed: u64) -> Self {
        Self {
            width,
            height,
            seed,
            total_ticks: 0,
            events: Vec::new(),
        }
    }

    pub fn record(&mut self, tick: u64, command: SimCommand) {
        self.events.push(ReplayEvent { tick, command });
    }

    /// Replays the log from the original seed/tick onto a fresh world.
    pub fn replay_world(&self) -> SimWorld {
        let mut world = SimWorld::generate_standalone_island(self.width, self.height, self.seed);
        let total = if self.total_ticks > 0 {
            self.total_ticks
        } else {
            self.events.iter().map(|e| e.tick + 1).max().unwrap_or(0)
        };
        for tick in 0..total {
            for ev in self.events.iter().filter(|e| e.tick == tick) {
                world.apply_command(ev.command.clone());
            }
            world.step_tick();
        }
        world
    }
}

// ---------------------------------------------------------------------------
// Map editor & WLD export/import + validation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EditorBrush {
    Raise(u8),
    Lower(u8),
    BiomeUp(BiomeKind),
    BiomeDown(BiomeKind),
    Tree(u8),
    Granite(u8),
    Critter(u8),
    Resource(UndergroundResource),
    Hq(u8),
    ClearObject,
}

pub fn apply_editor_brush(world: &mut SimWorld, node: HexNode, brush: EditorBrush) -> bool {
    let w = world.width;
    let h = world.height;
    if node.x >= w || node.y >= h {
        return false;
    }
    let idx = node.index(w);
    match brush {
        EditorBrush::Raise(d) => {
            world.heights[idx] = world.heights[idx].saturating_add(d).min(30);
        }
        EditorBrush::Lower(d) => {
            world.heights[idx] = world.heights[idx].saturating_sub(d);
        }
        EditorBrush::BiomeUp(b) => world.tri_up[idx] = b,
        EditorBrush::BiomeDown(b) => world.tri_down[idx] = b,
        EditorBrush::Tree(age) => {
            world.tree_age[idx] = age.min(4);
            world.granite[idx] = 0;
        }
        EditorBrush::Granite(q) => {
            world.granite[idx] = q.min(6);
            world.tree_age[idx] = 0;
        }
        EditorBrush::Critter(species) => {
            let id = world.critters.iter().map(|c| c.id).max().unwrap_or(0) + 1;
            let dir = crate::hex::HexDir::East;
            let target = crate::hex::step_toroidal(node, dir, w, h);
            world.critters.push(crate::world::Critter {
                id,
                node,
                target,
                dir,
                progress_permille: 0,
                species: species % 4,
            });
        }
        EditorBrush::Resource(res) => world.resources[idx] = res,
        EditorBrush::Hq(player) => {
            world.hq_nodes.retain(|&(pid, _, _)| pid != player);
            let nation = NATIONS[(player as usize) % NATIONS.len()];
            world.hq_nodes.push((player, nation, node));
            world.tree_age[idx] = 0;
            world.granite[idx] = 0;
        }
        EditorBrush::ClearObject => {
            world.tree_age[idx] = 0;
            world.granite[idx] = 0;
        }
    }
    recompute_all_sites(world, None);
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StartValidation {
    pub valid: bool,
    pub errors: Vec<String>,
    pub hq_count: u8,
    pub buildable_tiles: u32,
    pub has_coal: bool,
    pub has_iron: bool,
    pub has_gold: bool,
    pub has_granite: bool,
    pub has_water: bool,
    pub has_fish: bool,
}

pub fn validate_start(world: &SimWorld) -> StartValidation {
    let mut v = StartValidation::default();
    let w = world.width;
    let h = world.height;
    if w < 16 || h < 16 {
        v.errors
            .push("Karte muss mindestens 16x16 groß sein".to_string());
    }
    let hq_nodes: Vec<HexNode> = world.hq_nodes.iter().map(|&(_, _, n)| n).collect();
    v.hq_count = hq_nodes.len() as u8;
    if v.hq_count < 2 {
        v.errors
            .push("Mindestens 2 HQ-Startplätze erforderlich".to_string());
    }
    let mut seen = std::collections::BTreeSet::new();
    for &n in &hq_nodes {
        if n.x >= w || n.y >= h {
            v.errors
                .push(format!("HQ ({},{}) liegt außerhalb der Karte", n.x, n.y));
            continue;
        }
        if !seen.insert(n) {
            v.errors
                .push(format!("Doppelter HQ-Startplatz bei ({},{})", n.x, n.y));
        }
        let idx = n.index(w);
        if world.heights[idx] < 2 || world.heights[idx] > 16 {
            v.errors
                .push(format!("HQ ({},{}) liegt auf ungeeigneter Höhe", n.x, n.y));
        }
    }
    for i in 0..world.heights.len() {
        if world.heights[i] > 1 && world.heights[i] <= 15 {
            v.buildable_tiles += 1;
        }
        match world.resources[i] {
            UndergroundResource::Coal(q) if q > 0 => v.has_coal = true,
            UndergroundResource::Iron(q) if q > 0 => v.has_iron = true,
            UndergroundResource::Gold(q) if q > 0 => v.has_gold = true,
            UndergroundResource::Granite(q) if q > 0 => v.has_granite = true,
            UndergroundResource::Water(q) if q > 0 => v.has_water = true,
            UndergroundResource::Fish(q) if q > 0 => v.has_fish = true,
            _ => {}
        }
    }
    if world.granite.iter().any(|&g| g > 0) {
        v.has_granite = true;
    }
    if world.tree_age.iter().filter(|&&a| a > 0).count() < 10 {
        v.errors
            .push("Zu wenig Bäume für den Siedlungsstart".to_string());
    }
    if v.buildable_tiles < 40 {
        v.errors.push("Zu wenig bebaubares Land".to_string());
    }
    if !v.has_coal {
        v.errors.push("Kein Kohlevorkommen vorhanden".to_string());
    }
    if !v.has_iron {
        v.errors.push("Kein Eisenvorkommen vorhanden".to_string());
    }
    if !v.has_gold {
        v.errors.push("Kein Goldvorkommen vorhanden".to_string());
    }
    if !v.has_granite {
        v.errors.push("Kein Granitvorkommen vorhanden".to_string());
    }
    if !v.has_water {
        v.errors.push("Keine Wasserader vorhanden".to_string());
    }
    if !v.has_fish {
        v.errors.push("Keine Fischgründe vorhanden".to_string());
    }
    v.valid = v.errors.is_empty();
    v
}

fn biome_to_texture_id(biome: BiomeKind, harbor: bool) -> u8 {
    let base = match biome {
        BiomeKind::Steppe => 0x00,
        BiomeKind::MountainRock => 0x01,
        BiomeKind::SnowPeak => 0x02,
        BiomeKind::Swamp => 0x03,
        BiomeKind::SandBeach => 0x04,
        BiomeKind::ShallowWater => 0x05,
        BiomeKind::DeepWater => 0x06,
        BiomeKind::Meadow => 0x08,
        BiomeKind::FlowerMeadow => 0x0F,
        BiomeKind::MountainMeadow => 0x12,
        BiomeKind::Lava => 0x10,
    };
    if harbor { base | 0x40 } else { base }
}

/// Converts the current simulation world into a clean-room `.WLD` map structure
/// (usable for editor export).
pub fn world_to_wld_map(world: &SimWorld, title: &str) -> WldMap {
    let w = world.width;
    let h = world.height;
    let n = (w as usize) * (h as usize);
    let mut tex_up = Vec::with_capacity(n);
    let mut tex_down = Vec::with_capacity(n);
    for i in 0..n {
        tex_up.push(biome_to_texture_id(world.tri_up[i], world.harbor_spots[i]));
        tex_down.push(biome_to_texture_id(
            world.tri_down[i],
            world.harbor_spots[i],
        ));
    }
    let mut object_type = vec![0u8; n];
    let mut object_index = vec![1u8; n];
    for i in 0..n {
        if world.tree_age[i] > 0 {
            object_type[i] = 0xC4;
            object_index[i] = world.tree_age[i].saturating_sub(1) & 3;
        } else if world.granite[i] > 0 {
            object_type[i] = 0xCC;
            object_index[i] = world.granite[i].clamp(1, 6);
        }
    }
    let mut hq_x = [0xFFFFu16; 7];
    let mut hq_y = [0xFFFFu16; 7];
    let mut uses = [false; 7];
    for &(pid, _, node) in &world.hq_nodes {
        if (pid as usize) < 7 {
            hq_x[pid as usize] = node.x;
            hq_y[pid as usize] = node.y;
            uses[pid as usize] = true;
        }
    }
    for b in &world.economy.buildings {
        if b.kind == BuildingKind::Headquarters
            && (b.player as usize) < 7
            && !uses[b.player as usize]
        {
            hq_x[b.player as usize] = b.node.x;
            hq_y[b.player as usize] = b.node.y;
            uses[b.player as usize] = true;
        }
    }
    let player_count = uses.iter().filter(|&&u| u).count().max(1) as u8;
    let resources: Vec<u8> = world.resources.iter().map(|r| r.encode()).collect();
    let animals_layer = world
        .critters
        .iter()
        .filter(|c| c.node.x < w && c.node.y < h)
        .fold(vec![0u8; n], |mut acc, c| {
            acc[c.node.index(w)] = c.species & 0x0F;
            acc
        });
    WldMap {
        title: title.to_string(),
        author: "S2-HD-Editor".to_string(),
        width: w,
        height: h,
        landscape: LandscapeType::Greenland,
        player_count,
        hq_x,
        hq_y,
        invalid_flag: 0,
        player_faces: [0; 7],
        areas: vec![WldArea::default(); 250],
        blocks: WldBlocks {
            heights: world.heights.clone(),
            tex_up,
            tex_down,
            roads: vec![0; n],
            object_index,
            object_type,
            animals_layer,
            unknown7: vec![0; n],
            build_sites: vec![4; n],
            unknown9: vec![7; n],
            unknown10: vec![0; n],
            resources,
            gouraud: vec![64; n],
            passability_areas: vec![1; n],
        },
        extra_animals: Vec::new(),
        had_shifted_header: false,
    }
}

/// Binary `.WLD` export helper.
pub fn export_world_wld(world: &SimWorld, title: &str) -> Vec<u8> {
    world_to_wld_map(world, title).to_wld_bytes()
}

/// Import helper returning a fresh `SimWorld` from binary `.WLD` bytes.
pub fn import_world_wld(bytes: &[u8], seed: u64) -> Result<SimWorld, String> {
    let map = WldMap::parse(bytes).map_err(|e| e.to_string())?;
    Ok(SimWorld::from_wld_map(&map, seed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campaign_and_world_mission_counts() {
        assert_eq!(CampaignKind::Roman.mission_count(), 10);
        assert_eq!(CampaignKind::World.mission_count(), 9);
        assert_eq!(Ware::ALL.len(), crate::ware::WARE_COUNT);
    }
}
