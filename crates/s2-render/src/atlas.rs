//! Canonical HD & Original Sprite Atlas layout (`9 × 1024 × 1024` `TEXTURE_2D_ARRAY`)
//! and deterministic particle emitter types for `s2-render` and `web/`.
//!
//! Layout overview (`1024 × 1024` per layer):
//! - **Layers `0..=3` (Nation Architecture, `8 × 8 = 64` cells of `128 × 128` px):**
//!   - Layer 0: `Romans` (Ashlar stone, terracotta barrel-tile roofs, classical arches & columns)
//!   - Layer 1: `Vikings` (Dark pine/oak log beams, wood shingles, carved dragon gable finials)
//!   - Layer 2: `Nubians` (Golden ochre mudbrick, sandstone domes, crenellated roof terraces)
//!   - Layer 3: `Asians` (Curved jade/crimson pagoda roofs, white plaster Fachwerk, bamboo)
//!   - Within each Nation Layer (`0..64` cells at `128 × 128`):
//!     - `0..=31`: Finished buildings (`RenderBuildingKind` `0..=31`)
//!     - `32..=51`: `5 FootprintClasses × 4 Construction Stages` (`Baustufe 1..4`)
//!     - `52..=56`: `5 FootprintClasses × Smoking Ruin`
//!     - `57..=58`: Border stones (`57` land Grenzstein, `58` coastal Grenzstein)
//!     - `59..=62`: 4-frame Nation mechanical overlay (windmill sails / waterwheel)
//!     - `63`: Glowing forge / oven overlay
//! - **Layer `4` (`Settlers A`, `16 × 16 = 256` cells of `64 × 64` px):**
//!   - `0..=239`: Professions `0..=9` × 6 directions × 4 walk/work frames
//!   - `240..=251`: Pack Donkey (unloaded) × 6 directions × 2 stride frames
//!   - `252..=255`: Pack Donkey (loaded panniers) × 4 directional/stride variants
//! - **Layer `5` (`Settlers B`, `16 × 16 = 256` cells of `64 × 64` px):**
//!   - `0..=239`: Professions `10..=19` × 6 directions × 4 walk/work frames
//!   - `240..=251`: Rowboat × 6 directions × 2 oar-stroke frames
//! - **Layer `6` (`Settlers C, Transport Ships & Wildlife`, `16 × 16 = 256` cells of `64 × 64` px):**
//!   - `0..=167`: Professions `20..=26` × 6 directions × 4 walk/work frames
//!   - `168..=179`: Transport Ship (`Großes Transportschiff`) × 6 directions × 2 sail/wave frames
//!   - `180..=251`: Wild Animals (`6 species` × 6 directions × 2 stride frames)
//! - **Layer `7` (`5 Soldier Ranks, Trees, Grain Fields, Granite, Wares, Signs & Flags`, `16 × 16 = 256` cells of `64 × 64` px):**
//!   - `0..=119`: 5 Soldier Ranks (`Gefreiter`..`General`) × 6 directions × 4 march/duel frames
//!   - `120..=151`: 8 Tree Species × 4 growth stages
//!   - `152..=155`: 4 Falling Tree tilt frames
//!   - `156..=159`: 4 Grain Field stages (`Saat`, `Spross`, `Reife`, `Ernte`)
//!   - `160..=165`: 6 Granite boulder clusters (`1..=6`)
//!   - `166..=197`: 32 Ware icons (all 31 `WareType`s + `TransportShip` emblem)
//!   - `198..=213`: 16 Geologist resource signs (Coal/Iron/Gold/Granite/Water × Small/Medium/Large + Empty)
//!   - `214..=225`: 12 Waving Flags (`Normal`, `Main`, `Harbor` × 4 wind-wave frames)
//!   - `226..=231`: 6 Building-Site badges (`Flag`, `Mine`, `Hut`, `House`, `Castle`, `Harbor`)
//!   - `232..=235`: 4 Waterwheel splash frames
//!   - `236..=239`: 4 Windmill canvas sail frames
//!   - `240..=243`: 4 Catapult boulder & fire blaze frames
//! - **Layer `8` (`Original 1.51 Sprite Cache Layer`, `1024 × 1024`):**
//!   - Clean-room retro pixel-art fallback & dynamic imported `.LST` / `.BOB` sprite slots upscaled via GPU 3×3 xBRZ.

use s2_sim::{BuildingSite, HexDir, Nation};
use serde::{Deserialize, Serialize};

pub const ATLAS_TEXTURE_SIZE: u32 = 1024;
pub const ATLAS_HD_LAYER_COUNT: u8 = 8;
pub const ATLAS_ORIGINAL_CACHE_LAYER: u8 = 8;
pub const ATLAS_TOTAL_LAYERS: u8 = 9;

/// Footprint class of a building (determines scaffolding scale, ruin silhouette, and world draw size).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum FootprintClass {
    Mine = 0,
    Hut = 1,
    House = 2,
    Castle = 3,
    Harbor = 4,
}

/// All 32 Settlers II building types (`0..=31`, aligned 1-to-1 with `BuildingKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum RenderBuildingKind {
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

impl RenderBuildingKind {
    pub const COUNT: usize = 32;

    pub const ALL: [RenderBuildingKind; Self::COUNT] = [
        Self::Headquarters,
        Self::Warehouse,
        Self::Harbor,
        Self::Lumberjack,
        Self::Forester,
        Self::Sawmill,
        Self::Quarry,
        Self::Fisherman,
        Self::Hunter,
        Self::Farm,
        Self::Mill,
        Self::Bakery,
        Self::PigFarm,
        Self::Slaughterhouse,
        Self::Well,
        Self::Brewery,
        Self::DonkeyFarm,
        Self::CoalMine,
        Self::IronMine,
        Self::GoldMine,
        Self::GraniteMine,
        Self::IronSmelter,
        Self::Mint,
        Self::Toolsmith,
        Self::Smith,
        Self::Shipyard,
        Self::Catapult,
        Self::Barracks,
        Self::Guardhouse,
        Self::Watchtower,
        Self::Fortress,
        Self::ScoutTower,
    ];

    pub const fn from_u8(v: u8) -> Option<Self> {
        if (v as usize) < Self::COUNT {
            Some(Self::ALL[v as usize])
        } else {
            None
        }
    }

    pub const fn footprint(self) -> FootprintClass {
        match self {
            Self::CoalMine | Self::IronMine | Self::GoldMine | Self::GraniteMine => {
                FootprintClass::Mine
            }
            Self::Lumberjack
            | Self::Forester
            | Self::Quarry
            | Self::Fisherman
            | Self::Hunter
            | Self::Well
            | Self::Barracks
            | Self::ScoutTower => FootprintClass::Hut,
            Self::Sawmill
            | Self::Mill
            | Self::Bakery
            | Self::Slaughterhouse
            | Self::Brewery
            | Self::IronSmelter
            | Self::Mint
            | Self::Toolsmith
            | Self::Smith
            | Self::Shipyard
            | Self::Catapult
            | Self::Guardhouse
            | Self::Watchtower => FootprintClass::House,
            Self::Headquarters
            | Self::Warehouse
            | Self::Farm
            | Self::PigFarm
            | Self::DonkeyFarm
            | Self::Fortress => FootprintClass::Castle,
            Self::Harbor => FootprintClass::Harbor,
        }
    }

    pub const fn world_dimensions(self) -> (f32, f32) {
        match self.footprint() {
            FootprintClass::Mine => (62.0, 58.0),
            FootprintClass::Hut => (56.0, 56.0),
            FootprintClass::House => (76.0, 74.0),
            FootprintClass::Castle => match self {
                Self::Headquarters | Self::Fortress => (108.0, 102.0),
                _ => (94.0, 88.0),
            },
            FootprintClass::Harbor => (102.0, 96.0),
        }
    }
}

/// 4 visible construction/scaffolding stages (`Stage1`..`Stage4`), `Finished`, and `Ruin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum RenderConstructionStage {
    Stage1 = 0,
    Stage2 = 1,
    Stage3 = 2,
    Stage4 = 3,
    Finished = 4,
    Ruin = 5,
}

impl RenderConstructionStage {
    pub const ALL: [RenderConstructionStage; 6] = [
        Self::Stage1,
        Self::Stage2,
        Self::Stage3,
        Self::Stage4,
        Self::Finished,
        Self::Ruin,
    ];

    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Stage1,
            1 => Self::Stage2,
            2 => Self::Stage3,
            3 => Self::Stage4,
            5 => Self::Ruin,
            _ => Self::Finished,
        }
    }
}

/// All 27 Settlers II professions (`0..=26`, aligned 1-to-1 with `Profession`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum RenderProfession {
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

impl RenderProfession {
    pub const COUNT: usize = 27;

    pub const ALL: [RenderProfession; Self::COUNT] = [
        Self::Assistant,
        Self::Builder,
        Self::Planner,
        Self::Lumberjack,
        Self::Forester,
        Self::Stonecutter,
        Self::Fisherman,
        Self::Hunter,
        Self::Carpenter,
        Self::Farmer,
        Self::PigFarmer,
        Self::DonkeyFarmer,
        Self::Miller,
        Self::Baker,
        Self::Butcher,
        Self::Brewer,
        Self::Miner,
        Self::IronFounder,
        Self::Smith,
        Self::MintMaster,
        Self::Toolmaker,
        Self::Shipwright,
        Self::Scholar,
        Self::Scout,
        Self::Soldier,
        Self::Carrier,
        Self::Geologist,
    ];

    pub const fn from_u8(v: u8) -> Option<Self> {
        if (v as usize) < Self::COUNT {
            Some(Self::ALL[v as usize])
        } else {
            None
        }
    }
}

/// The 5 distinct Settlers II soldier ranks (`Gefreiter` to `General`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum RenderSoldierRank {
    Gefreiter = 0,
    Obergefreiter = 1,
    Feldwebel = 2,
    Offizier = 3,
    General = 4,
}

impl RenderSoldierRank {
    pub const COUNT: usize = 5;

    pub const ALL: [RenderSoldierRank; Self::COUNT] = [
        Self::Gefreiter,
        Self::Obergefreiter,
        Self::Feldwebel,
        Self::Offizier,
        Self::General,
    ];

    pub const fn from_u8(v: u8) -> Self {
        Self::ALL[(v as usize) % Self::COUNT]
    }
}

/// Geologist resource signs (5 resources × 3 yields + Empty = 16 signs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum RenderSignKind {
    CoalSmall = 0,
    CoalMedium = 1,
    CoalLarge = 2,
    IronSmall = 3,
    IronMedium = 4,
    IronLarge = 5,
    GoldSmall = 6,
    GoldMedium = 7,
    GoldLarge = 8,
    GraniteSmall = 9,
    GraniteMedium = 10,
    GraniteLarge = 11,
    WaterSmall = 12,
    WaterMedium = 13,
    WaterLarge = 14,
    Empty = 15,
}

impl RenderSignKind {
    pub const COUNT: usize = 16;

    pub const ALL: [RenderSignKind; Self::COUNT] = [
        Self::CoalSmall,
        Self::CoalMedium,
        Self::CoalLarge,
        Self::IronSmall,
        Self::IronMedium,
        Self::IronLarge,
        Self::GoldSmall,
        Self::GoldMedium,
        Self::GoldLarge,
        Self::GraniteSmall,
        Self::GraniteMedium,
        Self::GraniteLarge,
        Self::WaterSmall,
        Self::WaterMedium,
        Self::WaterLarge,
        Self::Empty,
    ];

    pub const fn from_u8(v: u8) -> Self {
        Self::ALL[(v as usize) % Self::COUNT]
    }
}

/// 4 grain crop growth stages (`Saat`, `Spross`, `Reife`, `Ernte`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum RenderCropStage {
    Sown = 0,
    Sprouting = 1,
    Ripe = 2,
    Harvested = 3,
}

impl RenderCropStage {
    pub const ALL: [RenderCropStage; 4] =
        [Self::Sown, Self::Sprouting, Self::Ripe, Self::Harvested];

    pub const fn from_u8(v: u8) -> Self {
        Self::ALL[(v as usize) & 3]
    }
}

/// 3 flag types (`Normal`, `Main` HQ/fortress flag, `Harbor` coastal anchor flag).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum RenderFlagKind {
    Normal = 0,
    Main = 1,
    Harbor = 2,
}

/// All 5 visual particle effect categories required for authentic Settlers II atmosphere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ParticleKind {
    WoodChips = 0,
    ForgeSparks = 1,
    StoneDust = 2,
    ChimneySmoke = 3,
    RuinSmoke = 4,
}

/// Exact GPU UV & world-space quad placement specification for a sprite cell.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpriteQuadSpec {
    pub layer: u8,
    pub cell_index: u16,
    pub grid_dim: u8,
    pub uv_x: f32,
    pub uv_y: f32,
    pub uv_size: f32,
    pub draw_w: f32,
    pub draw_h: f32,
    pub anchor_y: f32,
}

#[inline]
const fn cell_128(
    layer: u8,
    cell_index: u8,
    draw_w: f32,
    draw_h: f32,
    anchor_y: f32,
) -> SpriteQuadSpec {
    let col = (cell_index & 7) as f32;
    let row = ((cell_index >> 3) & 7) as f32;
    SpriteQuadSpec {
        layer,
        cell_index: cell_index as u16,
        grid_dim: 8,
        uv_x: col * 0.125,
        uv_y: row * 0.125,
        uv_size: 0.125,
        draw_w,
        draw_h,
        anchor_y,
    }
}

#[inline]
const fn cell_64(
    layer: u8,
    cell_index: u8,
    draw_w: f32,
    draw_h: f32,
    anchor_y: f32,
) -> SpriteQuadSpec {
    let col = (cell_index & 15) as f32;
    let row = ((cell_index >> 4) & 15) as f32;
    SpriteQuadSpec {
        layer,
        cell_index: cell_index as u16,
        grid_dim: 16,
        uv_x: col * 0.0625,
        uv_y: row * 0.0625,
        uv_size: 0.0625,
        draw_w,
        draw_h,
        anchor_y,
    }
}

/// Resolve any of the `4 Nations × 32 Buildings × (4 Construction Stages + Finished + Ruin)` sprites.
#[inline]
pub const fn building_sprite(
    nation: Nation,
    kind: RenderBuildingKind,
    stage: RenderConstructionStage,
) -> SpriteQuadSpec {
    let layer = nation as u8; // 0..=3
    let (w, h) = kind.world_dimensions();
    let fp = kind.footprint() as u8;
    let cell = match stage {
        RenderConstructionStage::Finished => kind as u8, // 0..=31
        RenderConstructionStage::Stage1 => 32 + fp * 4,
        RenderConstructionStage::Stage2 => 32 + fp * 4 + 1,
        RenderConstructionStage::Stage3 => 32 + fp * 4 + 2,
        RenderConstructionStage::Stage4 => 32 + fp * 4 + 3,
        RenderConstructionStage::Ruin => 52 + fp, // 52..=56
    };
    cell_128(layer, cell, w, h, -0.72)
}

/// Optional animated attachment for buildings (rotating windmill sails, rotating waterwheel, glowing forge).
#[inline]
pub const fn building_animated_overlay(
    nation: Nation,
    kind: RenderBuildingKind,
    anim_frame: u8,
) -> Option<SpriteQuadSpec> {
    let f = anim_frame & 3;
    match kind {
        RenderBuildingKind::Mill => Some(cell_64(7, 236 + f, 54.0, 54.0, -1.25)),
        RenderBuildingKind::Sawmill => Some(cell_64(7, 232 + f, 34.0, 34.0, -0.58)),
        RenderBuildingKind::IronSmelter
        | RenderBuildingKind::Smith
        | RenderBuildingKind::Toolsmith
        | RenderBuildingKind::Bakery => Some(cell_128(nation as u8, 63, 74.0, 72.0, -0.72)),
        _ => None,
    }
}

#[inline]
pub const fn border_stone_sprite(nation: Nation, coastal: bool) -> SpriteQuadSpec {
    let cell = if coastal { 58 } else { 57 };
    cell_128(nation as u8, cell, 22.0, 24.0, -0.75)
}

/// Resolve any of the `27 Professions × 6 Directions × 4 Walk/Work Frames`.
#[inline]
pub const fn profession_sprite(
    prof: RenderProfession,
    dir: HexDir,
    anim_frame: u8,
) -> SpriteQuadSpec {
    let p = prof as u8;
    let d = (dir as u8) % 6;
    let f = anim_frame & 3;
    let (layer, local_p) = if p < 10 {
        (4, p)
    } else if p < 20 {
        (5, p - 10)
    } else {
        (6, p - 20)
    };
    let cell = local_p * 24 + d * 4 + f;
    cell_64(layer, cell, 26.0, 32.0, -0.82)
}

/// Resolve any of the `5 Soldier Ranks × 6 Directions × 4 March/Duel Frames`.
#[inline]
pub const fn soldier_sprite(
    rank: RenderSoldierRank,
    dir: HexDir,
    anim_frame: u8,
) -> SpriteQuadSpec {
    let r = rank as u8;
    let d = (dir as u8) % 6;
    let f = anim_frame & 3;
    let cell = r * 24 + d * 4 + f;
    cell_64(7, cell, 28.0, 34.0, -0.82)
}

#[inline]
pub const fn donkey_sprite(dir: HexDir, anim_frame: u8, loaded: bool) -> SpriteQuadSpec {
    let d = (dir as u8) % 6;
    let cell = if loaded && d < 4 {
        252 + d
    } else {
        240 + d * 2 + (anim_frame & 1)
    };
    cell_64(4, cell, 30.0, 28.0, -0.80)
}

#[inline]
pub const fn rowboat_sprite(dir: HexDir, anim_frame: u8) -> SpriteQuadSpec {
    let d = (dir as u8) % 6;
    let cell = 240 + d * 2 + (anim_frame & 1);
    cell_64(5, cell, 38.0, 28.0, -0.65)
}

#[inline]
pub const fn transport_ship_sprite(dir: HexDir, anim_frame: u8) -> SpriteQuadSpec {
    let d = (dir as u8) % 6;
    let cell = 168 + d * 2 + (anim_frame & 1);
    cell_64(6, cell, 76.0, 74.0, -0.72)
}

#[inline]
pub const fn animal_sprite(species: u8, dir: HexDir, anim_frame: u8) -> SpriteQuadSpec {
    let sp = species % 6;
    let d = (dir as u8) % 6;
    let cell = 180 + sp * 12 + d * 2 + (anim_frame & 1);
    cell_64(6, cell, 24.0, 22.0, -0.78)
}

#[inline]
pub const fn tree_sprite(species: u8, age: u8) -> SpriteQuadSpec {
    let sp = species & 7;
    let st = if age <= 1 {
        0
    } else if age == 2 {
        1
    } else if age == 3 {
        2
    } else {
        3
    };
    let scale = 0.62 + (st as f32) * 0.14;
    let cell = 120 + sp * 4 + st;
    cell_64(7, cell, 52.0 * scale, 64.0 * scale, -0.86)
}

#[inline]
pub const fn falling_tree_sprite(frame: u8) -> SpriteQuadSpec {
    let cell = 152 + (frame & 3);
    cell_64(7, cell, 58.0, 58.0, -0.80)
}

#[inline]
pub const fn crop_field_sprite(stage: RenderCropStage) -> SpriteQuadSpec {
    let cell = 156 + (stage as u8);
    cell_64(7, cell, 46.0, 34.0, -0.45)
}

#[inline]
pub const fn granite_sprite(amount: u8) -> SpriteQuadSpec {
    let clamped = if amount == 0 {
        0
    } else if amount > 6 {
        5
    } else {
        amount - 1
    };
    let scale = 0.72 + (clamped as f32) * 0.06;
    let cell = 160 + clamped;
    cell_64(7, cell, 38.0 * scale, 34.0 * scale, -0.76)
}

#[inline]
pub const fn ware_sprite(ware_id: u8) -> SpriteQuadSpec {
    let cell = 166 + (ware_id & 31);
    cell_64(7, cell, 16.0, 16.0, -0.55)
}

#[inline]
pub const fn geologist_sign_sprite(sign: RenderSignKind) -> SpriteQuadSpec {
    let cell = 198 + (sign as u8);
    cell_64(7, cell, 22.0, 26.0, -0.84)
}

#[inline]
pub const fn flag_sprite(kind: RenderFlagKind, wave_frame: u8) -> SpriteQuadSpec {
    let cell = 214 + (kind as u8) * 4 + (wave_frame & 3);
    let (w, h) = match kind {
        RenderFlagKind::Normal => (28.0, 36.0),
        RenderFlagKind::Main => (32.0, 42.0),
        RenderFlagKind::Harbor => (32.0, 40.0),
    };
    cell_64(7, cell, w, h, -0.88)
}

#[inline]
pub const fn building_site_sprite(site: BuildingSite) -> Option<SpriteQuadSpec> {
    match site {
        BuildingSite::None => None,
        BuildingSite::Flag => Some(cell_64(7, 226, 22.0, 22.0, -0.35)),
        BuildingSite::Mine => Some(cell_64(7, 227, 24.0, 24.0, -0.35)),
        BuildingSite::Hut => Some(cell_64(7, 228, 24.0, 24.0, -0.35)),
        BuildingSite::House => Some(cell_64(7, 229, 26.0, 26.0, -0.35)),
        BuildingSite::Castle => Some(cell_64(7, 230, 28.0, 28.0, -0.35)),
        BuildingSite::Harbor => Some(cell_64(7, 231, 28.0, 28.0, -0.35)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use s2_sim::WareType;
    use std::collections::BTreeSet;

    fn assert_valid_spec(spec: SpriteQuadSpec) {
        assert!(spec.layer < ATLAS_HD_LAYER_COUNT);
        assert!(spec.uv_x >= 0.0 && spec.uv_x < 1.0);
        assert!(spec.uv_y >= 0.0 && spec.uv_y < 1.0);
        assert!(spec.uv_size > 0.0 && spec.uv_x + spec.uv_size <= 1.0001);
        assert!(spec.uv_y + spec.uv_size <= 1.0001);
        assert!(spec.draw_w >= 12.0 && spec.draw_h >= 12.0);
    }

    #[test]
    fn covers_all_4_nations_x_32_buildings_x_stages_and_ruins() {
        let nations = [
            Nation::Romans,
            Nation::Vikings,
            Nation::Nubians,
            Nation::Asians,
        ];
        let mut finished_cells = BTreeSet::new();

        for nation in nations {
            for kind in RenderBuildingKind::ALL {
                for stage in RenderConstructionStage::ALL {
                    let spec = building_sprite(nation, kind, stage);
                    assert_valid_spec(spec);
                    assert_eq!(spec.layer, nation as u8);
                    assert_eq!(spec.grid_dim, 8);
                    if stage == RenderConstructionStage::Finished {
                        assert!(
                            finished_cells.insert((spec.layer, spec.cell_index)),
                            "duplicate finished building cell for {nation:?} {kind:?}"
                        );
                    }
                }
            }
        }
        // 4 nations * 32 finished buildings = 128 unique 128x128 cells
        assert_eq!(finished_cells.len(), 128);
    }

    #[test]
    fn covers_all_27_professions_x_6_directions_x_4_frames_uniquely() {
        let mut seen = BTreeSet::new();
        for prof in RenderProfession::ALL {
            for dir in HexDir::ALL {
                for frame in 0..4u8 {
                    let spec = profession_sprite(prof, dir, frame);
                    assert_valid_spec(spec);
                    assert!(
                        seen.insert((spec.layer, spec.cell_index)),
                        "collision for profession {prof:?} {dir:?} frame {frame}"
                    );
                }
            }
        }
        assert_eq!(seen.len(), 27 * 6 * 4);
    }

    #[test]
    fn covers_all_5_soldier_ranks_x_6_directions_x_4_frames_uniquely() {
        let mut seen = BTreeSet::new();
        for rank in RenderSoldierRank::ALL {
            for dir in HexDir::ALL {
                for frame in 0..4u8 {
                    let spec = soldier_sprite(rank, dir, frame);
                    assert_valid_spec(spec);
                    assert_eq!(spec.layer, 7);
                    assert!(
                        seen.insert((spec.layer, spec.cell_index)),
                        "collision for soldier rank {rank:?} {dir:?} frame {frame}"
                    );
                }
            }
        }
        assert_eq!(seen.len(), 5 * 6 * 4);
    }

    #[test]
    fn covers_all_wares_signs_trees_crops_ships_and_no_layer7_overlap() {
        let mut layer7 = BTreeSet::new();

        for rank in RenderSoldierRank::ALL {
            for dir in HexDir::ALL {
                for f in 0..4 {
                    assert!(layer7.insert(soldier_sprite(rank, dir, f).cell_index));
                }
            }
        }
        for sp in 0..8u8 {
            for age in 1..=4u8 {
                let spec = tree_sprite(sp, age);
                assert_valid_spec(spec);
                assert!(layer7.insert(spec.cell_index));
            }
        }
        for f in 0..4u8 {
            assert!(layer7.insert(falling_tree_sprite(f).cell_index));
        }
        for stage in RenderCropStage::ALL {
            assert!(layer7.insert(crop_field_sprite(stage).cell_index));
        }
        for amt in 1..=6u8 {
            assert!(layer7.insert(granite_sprite(amt).cell_index));
        }
        for ware in WareType::ALL {
            let spec = ware_sprite(ware as u8);
            assert_valid_spec(spec);
            assert!(layer7.insert(spec.cell_index));
        }
        // Extra ware slot 31 (TransportShip icon)
        assert!(layer7.insert(ware_sprite(31).cell_index));

        for sign in RenderSignKind::ALL {
            let spec = geologist_sign_sprite(sign);
            assert_valid_spec(spec);
            assert!(layer7.insert(spec.cell_index));
        }
        for fk in [
            RenderFlagKind::Normal,
            RenderFlagKind::Main,
            RenderFlagKind::Harbor,
        ] {
            for wf in 0..4u8 {
                assert!(layer7.insert(flag_sprite(fk, wf).cell_index));
            }
        }
        for site in [
            BuildingSite::Flag,
            BuildingSite::Mine,
            BuildingSite::Hut,
            BuildingSite::House,
            BuildingSite::Castle,
            BuildingSite::Harbor,
        ] {
            let spec = building_site_sprite(site).expect("site sprite");
            assert!(layer7.insert(spec.cell_index));
        }

        // Verify donkeys, rowboats, transport ships & animals on layers 4..6
        for dir in HexDir::ALL {
            for f in 0..2u8 {
                assert_valid_spec(donkey_sprite(dir, f, false));
                assert_valid_spec(rowboat_sprite(dir, f));
                assert_valid_spec(transport_ship_sprite(dir, f));
                for sp in 0..6u8 {
                    assert_valid_spec(animal_sprite(sp, dir, f));
                }
            }
        }
    }
}
