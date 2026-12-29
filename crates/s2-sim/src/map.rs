//! Gelaendemodell, Sechseck-Nachbarschaften, Bauplatzberechnung und eingebaute Testkarten.
//!
//! Erfuellt u. a. Issue #8 (Gelaendemodell, Nachbarschaften, Bauflaechen, inkrementelle Neuberechnung).

use crate::rng::StateHasher;
use crate::types::{
    BuildRejectionReason, BuildSiteQuality, BuildingId, BuildingSize, Direction, FlagId,
    LandscapeTheme, MapObject, PlayerId, ResourceDeposit, ResourceKind, RoadId, Terrain, TileCoord,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Ein einzelner Knoten des Kartenrasters (inkl. beider Siedler-2-Dreiecke T1/T2 und Gouraud-Wert).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tile {
    pub elevation: u8,
    /// Oberes/rechtes Dreieck (`T1` / RSU).
    pub terrain: Terrain,
    /// Unteres/linkes Dreieck (`T2` / USD) fuer echte Siedler-2-Dreiecks-Uebergaenge (#30).
    #[serde(default = "default_meadow")]
    pub terrain_usd: Terrain,
    /// Gouraud-Beleuchtungswert (`0..255`, Standard 128).
    #[serde(default = "default_gouraud")]
    pub gouraud: u8,
    /// Ob flaches Wasser fuer Ruderboot-Wasserwege geeignet ist (#37).
    #[serde(default)]
    pub waterway_passable: bool,
    /// Optionaler Original-Wert aus WLD-Ebene 8 (`build_quality`) fuer Referenzpruefungen (#30).
    #[serde(default)]
    pub wld_build_quality: Option<u8>,
    pub object: MapObject,
    pub resource: Option<ResourceDeposit>,
    pub harbor_spot: bool,
    pub owner: Option<PlayerId>,
    pub flag_id: Option<FlagId>,
    pub building_id: Option<BuildingId>,
    pub road_ids: [Option<RoadId>; 6],
    /// Zwischengespeicherte maximale Bauplatzqualitaet (ohne Eigentuemerpruefung).
    pub cached_site: Option<BuildSiteQuality>,
}

fn default_meadow() -> Terrain {
    Terrain::Meadow
}

fn default_gouraud() -> u8 {
    128
}

impl Default for Tile {
    fn default() -> Self {
        Self {
            elevation: 10,
            terrain: Terrain::Meadow,
            terrain_usd: Terrain::Meadow,
            gouraud: 128,
            waterway_passable: false,
            wld_build_quality: None,
            object: MapObject::None,
            resource: None,
            harbor_spot: false,
            owner: None,
            flag_id: None,
            building_id: None,
            road_ids: [None; 6],
            cached_site: None,
        }
    }
}

/// Startplatz fuer einen Spieler auf der Karte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartPoint {
    pub slot: u8,
    pub coord: TileCoord,
}

/// Vollstaendiges Kartenmodell (grafik- und dateiformatunabhaengig).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldMap {
    pub name: String,
    pub source_id: String,
    pub width: u16,
    pub height: u16,
    pub theme: LandscapeTheme,
    pub wrap_edges: bool,
    pub harbors_allowed: bool,
    pub start_points: Vec<StartPoint>,
    pub tiles: Vec<Tile>,
}

impl WorldMap {
    pub fn new(
        name: impl Into<String>,
        source_id: impl Into<String>,
        width: u16,
        height: u16,
        theme: LandscapeTheme,
    ) -> Self {
        let len = (width as usize) * (height as usize);
        let mut map = Self {
            name: name.into(),
            source_id: source_id.into(),
            width,
            height,
            theme,
            wrap_edges: false,
            harbors_allowed: true,
            start_points: Vec::new(),
            tiles: vec![Tile::default(); len],
        };
        map.recompute_all_build_sites();
        map
    }

    pub fn in_bounds(&self, c: TileCoord) -> bool {
        c.x < self.width && c.y < self.height
    }

    pub fn idx(&self, c: TileCoord) -> Option<usize> {
        if self.in_bounds(c) {
            Some((c.y as usize) * (self.width as usize) + (c.x as usize))
        } else {
            None
        }
    }

    pub fn tile(&self, c: TileCoord) -> Option<&Tile> {
        self.idx(c).map(|i| &self.tiles[i])
    }

    pub fn tile_mut(&mut self, c: TileCoord) -> Option<&mut Tile> {
        self.idx(c).map(|i| &mut self.tiles[i])
    }

    /// Berechnet den direkten Nachbarn im versetzten Sechseck-Gitter (wie Siedler 2).
    /// Gerade Zeilen (`y % 2 == 0`) sind um 0.5 nach links versetzt gegenueber ungeraden Zeilen.
    pub fn neighbor(&self, c: TileCoord, dir: Direction) -> Option<TileCoord> {
        if !self.in_bounds(c) {
            return None;
        }
        let odd = (c.y & 1) == 1;
        let (dx, dy): (i32, i32) = match dir {
            Direction::West => (-1, 0),
            Direction::East => (1, 0),
            Direction::NorthWest => (if odd { 0 } else { -1 }, -1),
            Direction::NorthEast => (if odd { 1 } else { 0 }, -1),
            Direction::SouthWest => (if odd { 0 } else { -1 }, 1),
            Direction::SouthEast => (if odd { 1 } else { 0 }, 1),
        };

        let nx = c.x as i32 + dx;
        let ny = c.y as i32 + dy;

        if self.wrap_edges {
            let wx = nx.rem_euclid(self.width as i32) as u16;
            let wy = ny.rem_euclid(self.height as i32) as u16;
            Some(TileCoord::new(wx, wy))
        } else if nx >= 0 && ny >= 0 && nx < self.width as i32 && ny < self.height as i32 {
            Some(TileCoord::new(nx as u16, ny as u16))
        } else {
            None
        }
    }

    /// Alle existierenden Nachbarn mit ihrer Richtung.
    pub fn neighbors(&self, c: TileCoord) -> Vec<(Direction, TileCoord)> {
        Direction::ALL
            .into_iter()
            .filter_map(|d| self.neighbor(c, d).map(|n| (d, n)))
            .collect()
    }

    /// Prueft, ob zwei Felder direkte Nachbarn sind und gibt die Richtung zurueck.
    pub fn direction_between(&self, from: TileCoord, to: TileCoord) -> Option<Direction> {
        Direction::ALL
            .into_iter()
            .find(|&d| self.neighbor(from, d) == Some(to))
    }

    /// Bestimmt die naechstliegende 6-Richtungs-Blickrichtung zwischen zwei beliebigen Feldern
    /// (exakt bei direkten Nachbarn, sonst ueber den 2D-Hex-Richtungsvektor, Issue #52).
    pub fn facing_between(&self, from: TileCoord, to: TileCoord) -> Option<Direction> {
        if from == to {
            return None;
        }
        if let Some(exact) = self.direction_between(from, to) {
            return Some(exact);
        }
        let fx = from.x as f64 + if (from.y & 1) == 1 { 0.5 } else { 0.0 };
        let fy = from.y as f64 * 0.866_025_4;
        let tx = to.x as f64 + if (to.y & 1) == 1 { 0.5 } else { 0.0 };
        let ty = to.y as f64 * 0.866_025_4;
        let dx = tx - fx;
        let dy = ty - fy;
        let deg = dy.atan2(dx).to_degrees();
        let dir = if (-30.0..30.0).contains(&deg) {
            Direction::East
        } else if (30.0..90.0).contains(&deg) {
            Direction::SouthEast
        } else if (90.0..150.0).contains(&deg) {
            Direction::SouthWest
        } else if (-90.0..-30.0).contains(&deg) {
            Direction::NorthEast
        } else if (-150.0..-90.0).contains(&deg) {
            Direction::NorthWest
        } else {
            Direction::West
        };
        Some(dir)
    }

    /// Sechseck-Abstand (Manhattan-Approximation ueber Axial-Umrechnung).
    pub fn distance(a: TileCoord, b: TileCoord) -> u32 {
        let to_cube = |c: TileCoord| -> (i32, i32, i32) {
            let col = c.x as i32;
            let row = c.y as i32;
            let x = col - ((row - (row & 1)) / 2);
            let z = row;
            let y = -x - z;
            (x, y, z)
        };
        let (ax, ay, az) = to_cube(a);
        let (bx, by, bz) = to_cube(b);
        (((ax - bx).abs() + (ay - by).abs() + (az - bz).abs()) / 2) as u32
    }

    /// Alle Felder innerhalb eines Sechseck-Radius (inklusive Zentrum).
    pub fn tiles_in_radius(&self, center: TileCoord, radius: u8) -> Vec<TileCoord> {
        let mut visited = BTreeSet::new();
        let mut frontier = vec![center];
        visited.insert(center);
        for _ in 0..radius {
            let mut next = Vec::new();
            for c in frontier {
                for (_, n) in self.neighbors(c) {
                    if visited.insert(n) {
                        next.push(n);
                    }
                }
            }
            frontier = next;
        }
        visited.into_iter().collect()
    }

    /// Prueft, ob eine Strassenkante zwischen zwei benachbarten Feldern betretbar ist.
    pub fn is_road_edge_valid(
        &self,
        a: TileCoord,
        b: TileCoord,
    ) -> Result<(), BuildRejectionReason> {
        if self.direction_between(a, b).is_none() {
            return Err(BuildRejectionReason::OutOfBounds);
        }
        let ta = self.tile(a).ok_or(BuildRejectionReason::OutOfBounds)?;
        let tb = self.tile(b).ok_or(BuildRejectionReason::OutOfBounds)?;
        if !ta.terrain.is_passable_land() || !tb.terrain.is_passable_land() {
            return Err(BuildRejectionReason::UnpassableTerrain);
        }
        if ta.elevation.abs_diff(tb.elevation) > 4 {
            return Err(BuildRejectionReason::TooSteep);
        }
        for t in [ta, tb] {
            if matches!(t.object, MapObject::Stone { .. }) {
                return Err(BuildRejectionReason::BlockedByStone);
            }
        }
        Ok(())
    }

    /// Berechnet die Bauplatzqualitaet fuer ein einzelnes Feld (rein geometrisch/belegungsbasiert).
    pub fn evaluate_site_geometry(
        &self,
        c: TileCoord,
    ) -> Result<BuildSiteQuality, BuildRejectionReason> {
        let t = self.tile(c).ok_or(BuildRejectionReason::OutOfBounds)?;
        if !t.terrain.is_passable_land() {
            return Err(BuildRejectionReason::UnpassableTerrain);
        }
        if t.building_id.is_some() {
            return Err(BuildRejectionReason::OccupiedByBuilding);
        }
        if t.flag_id.is_some() {
            return Err(BuildRejectionReason::OccupiedByFlag);
        }
        if t.road_ids.iter().any(|r| r.is_some()) {
            return Err(BuildRejectionReason::OccupiedByRoad);
        }
        if matches!(t.object, MapObject::Tree { .. }) {
            return Err(BuildRejectionReason::BlockedByTree);
        }
        if matches!(t.object, MapObject::Stone { .. }) {
            return Err(BuildRejectionReason::BlockedByStone);
        }

        // Pruefe die klassische Fahnenposition suedoestlich des Gebaeudes.
        let flag_pos = self.neighbor(c, Direction::SouthEast);
        let flag_ok = flag_pos.is_some_and(|fp| {
            self.tile(fp).is_some_and(|ft| {
                ft.terrain.is_passable_land()
                    && ft.building_id.is_none()
                    && !matches!(ft.object, MapObject::Stone { .. })
                    && t.elevation.abs_diff(ft.elevation) <= 3
            })
        });

        // Maximale Steigung zu direkten Nachbarn.
        let max_slope = self
            .neighbors(c)
            .into_iter()
            .filter_map(|(_, n)| self.tile(n).map(|nt| t.elevation.abs_diff(nt.elevation)))
            .max()
            .unwrap_or(0);

        if t.terrain.is_mountain() {
            if flag_ok && max_slope <= 4 {
                return Ok(BuildSiteQuality::Mine);
            }
            return Ok(BuildSiteQuality::FlagOnly);
        }

        if !flag_ok {
            return Ok(BuildSiteQuality::FlagOnly);
        }

        if max_slope > 3 {
            return Ok(BuildSiteQuality::FlagOnly);
        }

        // Pruefe, ob direkte Nachbarn frei von Hindernissen/Wasser fuer groessere Gebaeude sind.
        let ring1 = self.neighbors(c);
        let ring1_clear = ring1.len() == 6
            && ring1.iter().all(|&(_, n)| {
                self.tile(n).is_some_and(|nt| {
                    nt.terrain.is_passable_land()
                        && !nt.terrain.is_mountain()
                        && nt.building_id.is_none()
                        && !matches!(nt.object, MapObject::Tree { .. } | MapObject::Stone { .. })
                        && t.elevation.abs_diff(nt.elevation) <= 2
                })
            });

        if !ring1_clear {
            return Ok(BuildSiteQuality::Hut);
        }

        // Fuer Burg / Hafen zusaetzlich pruefen, ob Ring 1 flach genug (Steigung <= 1) und kein Ring-1-Feld direkt belegt ist.
        let very_flat = ring1.iter().all(|&(_, n)| {
            self.tile(n)
                .is_some_and(|nt| t.elevation.abs_diff(nt.elevation) <= 1 && nt.flag_id.is_none())
        });

        if t.harbor_spot && self.harbors_allowed && very_flat {
            // Hafen braucht mindestens ein Wasserfeld in Radius 2.
            let near_water = self
                .tiles_in_radius(c, 2)
                .into_iter()
                .any(|nc| self.tile(nc).is_some_and(|nt| nt.terrain.is_water()));
            if near_water {
                return Ok(BuildSiteQuality::Harbor);
            }
        }

        if very_flat && max_slope <= 1 {
            Ok(BuildSiteQuality::Castle)
        } else {
            Ok(BuildSiteQuality::House)
        }
    }

    /// Prueft konkret, ob ein Gebaeude bestimmter Groesse fuer `player` gebaut werden darf.
    pub fn check_building_placement(
        &self,
        c: TileCoord,
        size: BuildingSize,
        player: PlayerId,
    ) -> Result<(), BuildRejectionReason> {
        let t = self.tile(c).ok_or(BuildRejectionReason::OutOfBounds)?;
        if t.owner != Some(player) {
            return Err(BuildRejectionReason::NotOwnedTerritory);
        }
        if size == BuildingSize::Harbor && !self.harbors_allowed {
            return Err(BuildRejectionReason::HarborDisabledByScenario);
        }

        let site = self.evaluate_site_geometry(c)?;
        if size == BuildingSize::Mine {
            if site == BuildSiteQuality::Mine {
                return Ok(());
            }
            return Err(if t.terrain.is_mountain() {
                BuildRejectionReason::FlagSpaceBlocked
            } else {
                BuildRejectionReason::RequiresMountain
            });
        }
        if size == BuildingSize::Harbor {
            if site == BuildSiteQuality::Harbor {
                return Ok(());
            }
            return Err(BuildRejectionReason::RequiresHarborSpot);
        }
        if site == BuildSiteQuality::FlagOnly {
            let flag_pos = self.neighbor(c, Direction::SouthEast);
            let flag_blocked = flag_pos.is_none_or(|fp| {
                self.tile(fp)
                    .is_none_or(|ft| !ft.terrain.is_passable_land() || ft.building_id.is_some())
            });
            return Err(if flag_blocked {
                BuildRejectionReason::FlagSpaceBlocked
            } else {
                BuildRejectionReason::TooSteep
            });
        }
        if site.supports_size(size) {
            Ok(())
        } else {
            Err(BuildRejectionReason::SiteTooSmall)
        }
    }

    /// Berechnet `cached_site` fuer die gesamte Karte neu.
    pub fn recompute_all_build_sites(&mut self) {
        for y in 0..self.height {
            for x in 0..self.width {
                let c = TileCoord::new(x, y);
                let q = self.evaluate_site_geometry(c).ok();
                if let Some(t) = self.tile_mut(c) {
                    t.cached_site = q;
                }
            }
        }
    }

    /// Aktualisiert nach dem Entfernen/Aendern eines Hindernisses inkrementell nur die betroffene Umgebung (Radius 2).
    pub fn recompute_build_sites_around(&mut self, center: TileCoord) {
        let affected = self.tiles_in_radius(center, 2);
        for c in affected {
            let q = self.evaluate_site_geometry(c).ok();
            if let Some(t) = self.tile_mut(c) {
                t.cached_site = q;
            }
        }
    }

    /// Entfernt ein Hindernis (z. B. gefaellter Baum / abgebauter Felsen) und aktualisiert Bauplaetze inkrementell.
    pub fn clear_object_at(&mut self, c: TileCoord) {
        if let Some(t) = self.tile_mut(c) {
            t.object = MapObject::None;
        }
        self.recompute_build_sites_around(c);
    }

    /// Setzt Eigentuemer im Radius um ein Zentrum (fuer HQ/Militaer).
    pub fn claim_territory(&mut self, center: TileCoord, radius: u8, player: PlayerId) {
        for c in self.tiles_in_radius(center, radius) {
            if let Some(t) = self.tile_mut(c)
                && t.terrain.is_passable_land()
            {
                t.owner = Some(player);
            }
        }
    }

    /// Prueft, ob eine Startposition gueltig ist (Burgplatz + Erreichbarkeit).
    pub fn is_valid_start_position(&self, c: TileCoord) -> bool {
        matches!(
            self.evaluate_site_geometry(c),
            Ok(BuildSiteQuality::Castle | BuildSiteQuality::Harbor)
        )
    }

    /// Deterministischer Hash der Karte (ohne fluessige Anzeigeinformationen).
    pub fn hash_into(&self, hasher: &mut StateHasher) {
        hasher.write_u16(self.width);
        hasher.write_u16(self.height);
        hasher.write_bool(self.wrap_edges);
        hasher.write_bool(self.harbors_allowed);
        for t in &self.tiles {
            hasher.write_u8(t.elevation);
            hasher.write_u8(t.terrain as u8);
            match t.object {
                MapObject::None => hasher.write_u8(0),
                MapObject::Tree { stage } => {
                    hasher.write_u8(1);
                    hasher.write_u8(stage);
                }
                MapObject::Stone { remaining } => {
                    hasher.write_u8(2);
                    hasher.write_u8(remaining);
                }
                MapObject::Decoration => hasher.write_u8(3),
                MapObject::Wheat { stage } => {
                    hasher.write_u8(4);
                    hasher.write_u8(stage);
                }
            }
            if let Some(r) = t.resource {
                hasher.write_u8(1);
                hasher.write_u8(r.kind as u8);
                hasher.write_u8(r.amount);
                hasher.write_bool(r.discovered);
            } else {
                hasher.write_u8(0);
            }
            hasher.write_bool(t.harbor_spot);
            hasher.write_u8(t.owner.unwrap_or(255));
            hasher.write_u32(t.flag_id.unwrap_or(0));
            hasher.write_u32(t.building_id.unwrap_or(0));
        }
    }

    /// Rohstoffverteilung in einem Radius um jeden Startpunkt (fuer den Editor-Pruefbericht #25).
    pub fn resource_summary_per_start(&self, radius: u8) -> Vec<BTreeMap<String, usize>> {
        self.start_points
            .iter()
            .map(|sp| {
                let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                for c in self.tiles_in_radius(sp.coord, radius) {
                    if let Some(t) = self.tile(c) {
                        if matches!(t.object, MapObject::Tree { .. }) {
                            *counts.entry("Baeume".into()).or_insert(0) += 1;
                        }
                        if let Some(MapObject::Stone { remaining }) = Some(t.object) {
                            *counts.entry("Felsen".into()).or_insert(0) += remaining as usize;
                        }
                        if let Some(r) = t.resource {
                            let label = match r.kind {
                                ResourceKind::Coal => "Kohle",
                                ResourceKind::IronOre => "Eisenerz",
                                ResourceKind::GoldOre => "Golderz",
                                ResourceKind::Granite => "Granit",
                                ResourceKind::Water => "Wasser",
                                ResourceKind::Fish => "Fisch",
                            };
                            *counts.entry(label.into()).or_insert(0) += r.amount as usize;
                        }
                    }
                }
                counts
            })
            .collect()
    }

    /// Eigene eigenstaendige Demo-Karte (laeuft ohne Originaldaten!).
    /// Enthaelt Kueste, Wasser, Hang, Gebirge mit Kohle/Eisen/Gold/Granit, Wald, Felsen und fruchtbare Ebene.
    pub fn builtin_demo_map() -> Self {
        let mut map = Self::new(
            "Gruenes Tal (Demo)",
            "builtin:demo-green-valley-v1",
            36,
            32,
            LandscapeTheme::Greenland,
        );

        for y in 0..map.height {
            for x in 0..map.width {
                let c = TileCoord::new(x, y);
                let t = map.tile_mut(c).unwrap();
                // Kueste und Wasser im Sueden/Suedosten
                if y >= 27 || (x >= 31 && y >= 22) {
                    t.terrain = Terrain::Water;
                    t.elevation = 6;
                    if (20..=28).contains(&x) && y == 28 {
                        t.resource = Some(ResourceDeposit {
                            kind: ResourceKind::Fish,
                            amount: 12,
                            discovered: true,
                        });
                    }
                } else if y == 26 || (x == 30 && y >= 22) {
                    t.terrain = Terrain::Coast;
                    t.elevation = 8;
                } else if y <= 6 && (10..=26).contains(&x) {
                    // Gebirgszug im Norden mit Rohstoffen
                    t.terrain = Terrain::Mountain;
                    t.elevation = 14 + ((6 - y) as u8).min(3);
                    if (11..=16).contains(&x) && y >= 3 {
                        t.resource = Some(ResourceDeposit {
                            kind: ResourceKind::Coal,
                            amount: 14,
                            discovered: false,
                        });
                    } else if (17..=21).contains(&x) && y >= 3 {
                        t.resource = Some(ResourceDeposit {
                            kind: ResourceKind::IronOre,
                            amount: 10,
                            discovered: false,
                        });
                    } else if (22..=24).contains(&x) && y >= 3 {
                        t.resource = Some(ResourceDeposit {
                            kind: ResourceKind::GoldOre,
                            amount: 8,
                            discovered: false,
                        });
                    } else if (25..=26).contains(&x) && y >= 3 {
                        t.resource = Some(ResourceDeposit {
                            kind: ResourceKind::Granite,
                            amount: 10,
                            discovered: false,
                        });
                    }
                } else if y == 7 && (10..=26).contains(&x) {
                    // Sanfter Hang vor dem Gebirge
                    t.terrain = Terrain::MountainMeadow;
                    t.elevation = 12;
                } else {
                    t.terrain = Terrain::Meadow;
                    t.elevation = 10;
                    // Grundwasser in der Ebene
                    if (x + y) % 3 == 0 {
                        t.resource = Some(ResourceDeposit {
                            kind: ResourceKind::Water,
                            amount: 16,
                            discovered: false,
                        });
                    }
                }
            }
        }

        // Waldgebiet westlich und oestlich der Startlichtung (gut erreichbar fuer Holzfaeller!)
        for y in 12..=20 {
            for x in 3..=6 {
                if let Some(t) = map.tile_mut(TileCoord::new(x, y))
                    && t.terrain == Terrain::Meadow
                {
                    t.object = MapObject::Tree { stage: 3 };
                }
            }
        }
        for y in 11..=17 {
            for x in 17..=20 {
                if let Some(t) = map.tile_mut(TileCoord::new(x, y))
                    && t.terrain == Terrain::Meadow
                {
                    t.object = MapObject::Tree { stage: 3 };
                }
            }
        }

        // Felsen nahe der Startlichtung
        for &(x, y) in &[(15, 21), (16, 21), (16, 22), (8, 9), (9, 9)] {
            if let Some(t) = map.tile_mut(TileCoord::new(x, y)) {
                t.object = MapObject::Stone { remaining: 6 };
            }
        }

        // Hafenplatz an der Suedkueste
        if let Some(t) = map.tile_mut(TileCoord::new(14, 25)) {
            t.terrain = Terrain::Meadow;
            t.elevation = 9;
            t.harbor_spot = true;
        }
        // Suedkueste neben Hafenplatz glaetten
        for c in map.tiles_in_radius(TileCoord::new(14, 25), 1) {
            if let Some(t) = map.tile_mut(c)
                && t.terrain != Terrain::Water
            {
                t.elevation = 9;
            }
        }

        map.start_points = vec![
            StartPoint {
                slot: 0,
                coord: TileCoord::new(11, 15),
            },
            StartPoint {
                slot: 1,
                coord: TileCoord::new(26, 15),
            },
        ];

        // Kuesten- und Wasser-Hilfsfelder sowie Gouraud-Beleuchtung synchronisieren
        for i in 0..map.tiles.len() {
            map.tiles[i].terrain_usd = map.tiles[i].terrain;
        }
        // Kleiner Fluss/Teich im Nordwesten fuer Boot-Wasserwege markieren
        for y in 27..29 {
            for x in 10..=26 {
                if let Some(t) = map.tile_mut(TileCoord::new(x, y))
                    && t.terrain == Terrain::Water
                {
                    t.waterway_passable = true;
                }
            }
        }
        map.recompute_gouraud();
        map.recompute_all_build_sites();
        map
    }

    /// Zwei-Insel-Karte speziell fuer Seefahrt, Haefen und Expeditionen (Issue #19).
    pub fn builtin_two_islands_map() -> Self {
        let mut map = Self::new(
            "Zwei Inseln (Seefahrt)",
            "builtin:two-islands-v1",
            36,
            24,
            LandscapeTheme::Greenland,
        );

        for y in 0..map.height {
            for x in 0..map.width {
                let c = TileCoord::new(x, y);
                let t = map.tile_mut(c).unwrap();
                let west_island = (2..=13).contains(&x) && (3..=20).contains(&y);
                let east_island = (22..=33).contains(&x) && (3..=20).contains(&y);
                if west_island || east_island {
                    t.terrain = Terrain::Meadow;
                    t.elevation = 10;
                } else {
                    t.terrain = Terrain::Water;
                    t.elevation = 6;
                }
            }
        }

        // West-Hafenplatz (x=12, y=12) und Ost-Hafenplatz (x=23, y=12)
        // Kuestenstreifen an beiden Hafenplaetzen glaetten
        for &(hx, hy) in &[(12u16, 12u16), (23u16, 12u16)] {
            if let Some(t) = map.tile_mut(TileCoord::new(hx, hy)) {
                t.harbor_spot = true;
            }
        }

        // Wald auf beiden Inseln
        for y in 5..=9 {
            for x in 4..=6 {
                map.tile_mut(TileCoord::new(x, y)).unwrap().object = MapObject::Tree { stage: 3 };
            }
            for x in 29..=31 {
                map.tile_mut(TileCoord::new(x, y)).unwrap().object = MapObject::Tree { stage: 3 };
            }
        }

        map.start_points = vec![
            StartPoint {
                slot: 0,
                coord: TileCoord::new(7, 12),
            },
            StartPoint {
                slot: 1,
                coord: TileCoord::new(28, 12),
            },
        ];
        for i in 0..map.tiles.len() {
            map.tiles[i].terrain_usd = map.tiles[i].terrain;
            if map.tiles[i].terrain == Terrain::Water {
                map.tiles[i].waterway_passable = true;
            }
        }
        map.recompute_gouraud();
        map.recompute_all_build_sites();
        map
    }

    /// Grosse 256x256-Kontinentkarte fuer den 60-FPS-Grosssiedlungs-Lasttest (Issue #50).
    pub fn builtin_large_256_map() -> Self {
        let mut map = Self::new(
            "Grosser Kontinent (256x256)",
            "builtin:continent-256-v1",
            256,
            256,
            LandscapeTheme::Greenland,
        );
        for y in 0..map.height {
            for x in 0..map.width {
                let c = TileCoord::new(x, y);
                let dx = x as i32 - 128;
                let dy = y as i32 - 128;
                let r2 = dx * dx + dy * dy;
                let t = map.tile_mut(c).unwrap();
                if r2 > 118 * 118 {
                    t.terrain = Terrain::Water;
                    t.elevation = 6;
                } else if r2 > 112 * 112 {
                    t.terrain = Terrain::Coast;
                    t.elevation = 8;
                } else if (x % 64 > 26 && x % 64 < 38) && (y % 64 > 26 && y % 64 < 38) {
                    t.terrain = Terrain::Mountain;
                    t.elevation = 15;
                    t.resource = Some(ResourceDeposit {
                        kind: match (x + y) % 4 {
                            0 => ResourceKind::Coal,
                            1 => ResourceKind::IronOre,
                            2 => ResourceKind::GoldOre,
                            _ => ResourceKind::Granite,
                        },
                        amount: 14,
                        discovered: false,
                    });
                } else {
                    t.terrain = Terrain::Meadow;
                    t.elevation = 10 + (((x as i32 * 3 + y as i32 * 5) % 3) as u8);
                    if (x * 7 + y * 13) % 19 == 0 {
                        t.object = MapObject::Tree { stage: 3 };
                    } else if (x * 11 + y * 17) % 53 == 0 {
                        t.object = MapObject::Stone { remaining: 6 };
                    }
                }
                t.terrain_usd = t.terrain;
            }
        }
        let starts = [(64u16, 64u16), (192, 64), (64, 192), (192, 192)];
        for (slot, &(sx, sy)) in starts.iter().enumerate() {
            for c in map.tiles_in_radius(TileCoord::new(sx, sy), 4) {
                if let Some(t) = map.tile_mut(c) {
                    t.terrain = Terrain::Meadow;
                    t.terrain_usd = Terrain::Meadow;
                    t.elevation = 10;
                    t.object = MapObject::None;
                }
            }
            map.start_points.push(StartPoint {
                slot: slot as u8,
                coord: TileCoord::new(sx, sy),
            });
        }
        map.recompute_gouraud();
        map.recompute_all_build_sites();
        map
    }

    /// Berechnet weiche Gouraud-Schattierungswerte (`0..255`) aus den Nachbarhoehen.
    pub fn recompute_gouraud(&mut self) {
        for y in 0..self.height {
            for x in 0..self.width {
                let c = TileCoord::new(x, y);
                let e = self.tile(c).map_or(10, |t| t.elevation) as i16;
                let w = self
                    .neighbor(c, Direction::West)
                    .and_then(|n| self.tile(n))
                    .map_or(e, |t| t.elevation as i16);
                let nw = self
                    .neighbor(c, Direction::NorthWest)
                    .and_then(|n| self.tile(n))
                    .map_or(e, |t| t.elevation as i16);
                let se = self
                    .neighbor(c, Direction::SouthEast)
                    .and_then(|n| self.tile(n))
                    .map_or(e, |t| t.elevation as i16);
                let diff = (e - w) * 14 + (e - nw) * 10 - (se - e) * 6;
                if let Some(t) = self.tile_mut(c) {
                    t.gouraud = (128 + diff).clamp(48, 235) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_neighbor_inverses_hold_on_demo_map() {
        let map = WorldMap::builtin_demo_map();
        for y in 0..map.height {
            for x in 0..map.width {
                let c = TileCoord::new(x, y);
                for dir in Direction::ALL {
                    if let Some(n) = map.neighbor(c, dir) {
                        assert_eq!(
                            map.neighbor(n, dir.opposite()),
                            Some(c),
                            "Umkehrung fehlgeschlagen fuer {c:?} -> {dir:?} -> {n:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn demo_map_contains_required_biomes_and_valid_starts() {
        let map = WorldMap::builtin_demo_map();
        let has_water = map.tiles.iter().any(|t| t.terrain == Terrain::Water);
        let has_coast = map.tiles.iter().any(|t| t.terrain == Terrain::Coast);
        let has_slope = map
            .tiles
            .iter()
            .any(|t| t.terrain == Terrain::MountainMeadow);
        let has_mountain = map.tiles.iter().any(|t| t.terrain == Terrain::Mountain);
        let has_forest = map
            .tiles
            .iter()
            .any(|t| matches!(t.object, MapObject::Tree { .. }));
        let has_stone = map
            .tiles
            .iter()
            .any(|t| matches!(t.object, MapObject::Stone { .. }));
        let has_plain = map
            .tiles
            .iter()
            .any(|t| t.terrain == Terrain::Meadow && t.object == MapObject::None);

        assert!(
            has_water
                && has_coast
                && has_slope
                && has_mountain
                && has_forest
                && has_stone
                && has_plain
        );
        assert!(map.is_valid_start_position(map.start_points[0].coord));
        assert!(map.is_valid_start_position(map.start_points[1].coord));
    }

    #[test]
    fn incremental_recompute_after_obstacle_removal_matches_full_recompute() {
        let mut map = WorldMap::builtin_demo_map();
        let tree_coord = TileCoord::new(6, 15);
        assert!(matches!(
            map.tile(tree_coord).unwrap().object,
            MapObject::Tree { .. }
        ));
        assert_eq!(
            map.evaluate_site_geometry(tree_coord),
            Err(BuildRejectionReason::BlockedByTree)
        );

        map.clear_object_at(tree_coord);
        let incremental_snapshot: Vec<Option<BuildSiteQuality>> =
            map.tiles.iter().map(|t| t.cached_site).collect();

        map.recompute_all_build_sites();
        let full_snapshot: Vec<Option<BuildSiteQuality>> =
            map.tiles.iter().map(|t| t.cached_site).collect();

        assert_eq!(incremental_snapshot, full_snapshot);
        assert!(map.tile(tree_coord).unwrap().cached_site.is_some());
    }

    #[test]
    fn build_rejection_reasons_are_specific() {
        let mut map = WorldMap::builtin_demo_map();
        map.claim_territory(TileCoord::new(11, 15), 12, 0);

        assert_eq!(
            map.check_building_placement(TileCoord::new(35, 31), BuildingSize::Hut, 0),
            Err(BuildRejectionReason::NotOwnedTerritory)
        );
        assert_eq!(
            map.check_building_placement(TileCoord::new(6, 15), BuildingSize::Hut, 0),
            Err(BuildRejectionReason::BlockedByTree)
        );
        assert_eq!(
            map.check_building_placement(TileCoord::new(15, 21), BuildingSize::Hut, 0),
            Err(BuildRejectionReason::BlockedByStone)
        );
        assert_eq!(
            map.check_building_placement(TileCoord::new(11, 15), BuildingSize::Mine, 0),
            Err(BuildRejectionReason::RequiresMountain)
        );
    }
}
