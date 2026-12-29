//! Fahnen- und Wegenetz (Issue #11).
//!
//! Verwaltet Fahnen, Wegabschnitte, Wegvorschau, Teilung eines Weges durch eine
//! zusaetzliche Fahne, Abriss sowie deterministische Routenfindung und Teilnetze.

use crate::map::WorldMap;
use crate::rng::StateHasher;
use crate::types::{
    BuildRejectionReason, Direction, FlagId, PlayerId, RoadId, RoadKind, TileCoord, WareId,
};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

/// Maximale Warenkapazitaet einer Fahne (wie in Siedler 2).
pub const MAX_WARES_PER_FLAG: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flag {
    pub id: FlagId,
    pub owner: PlayerId,
    pub coord: TileCoord,
    /// Waren, die derzeit an dieser Fahne warten (FIFO-Reihenfolge).
    pub wares: Vec<WareId>,
    /// Verbundene Wegabschnitte je Richtung.
    pub roads: [Option<RoadId>; 6],
    /// Optionales Gebaeude nordwestlich dieser Fahne.
    pub attached_building: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoadSegment {
    pub id: RoadId,
    pub owner: PlayerId,
    pub flag_a: FlagId,
    pub flag_b: FlagId,
    /// Komplette Knotenfolge von `flag_a.coord` bis `flag_b.coord` (inklusive Endpunkte).
    pub path: Vec<TileCoord>,
    /// Landstrasse oder Boot-Wasserweg (#37).
    #[serde(default)]
    pub kind: RoadKind,
    /// Zugewiesener Traeger (oder Ruderboot-Fuehrer) fuer diesen Abschnitt.
    pub carrier: Option<u32>,
    /// Zweiter paralleler Traeger (echter Esel auf ausgebauter Eselstrasse, #37!).
    #[serde(default)]
    pub donkey_carrier: Option<u32>,
    /// Ob der Weg als Eselstrasse ausgebaut ist.
    pub is_donkey_road: bool,
    /// Nutzungszaehler fuer Ausbau/Statistik.
    pub traffic_count: u32,
}

impl RoadSegment {
    pub fn length(&self) -> u32 {
        self.path.len().saturating_sub(1) as u32
    }

    pub fn other_flag(&self, flag: FlagId) -> Option<FlagId> {
        if self.flag_a == flag {
            Some(self.flag_b)
        } else if self.flag_b == flag {
            Some(self.flag_a)
        } else {
            None
        }
    }
}

/// Ergebnis einer Wegvorschau vor dem eigentlichen Bau.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoadPreview {
    pub valid: bool,
    pub path: Vec<TileCoord>,
    pub target_flag: Option<FlagId>,
    pub rejection: Option<BuildRejectionReason>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoadNetwork {
    pub next_flag_id: FlagId,
    pub next_road_id: RoadId,
    pub flags: BTreeMap<FlagId, Flag>,
    pub roads: BTreeMap<RoadId, RoadSegment>,
}

impl RoadNetwork {
    pub fn new() -> Self {
        Self {
            next_flag_id: 1,
            next_road_id: 1,
            flags: BTreeMap::new(),
            roads: BTreeMap::new(),
        }
    }

    /// Prueft, ob eine Fahne an `coord` platziert werden darf (auch auf einem bestehenden Weg zum Teilen!).
    pub fn can_place_flag(
        &self,
        map: &WorldMap,
        owner: PlayerId,
        coord: TileCoord,
    ) -> Result<Option<RoadId>, BuildRejectionReason> {
        let tile = map.tile(coord).ok_or(BuildRejectionReason::OutOfBounds)?;
        if tile.owner != Some(owner) {
            return Err(BuildRejectionReason::NotOwnedTerritory);
        }
        if !tile.terrain.is_passable_land() {
            return Err(BuildRejectionReason::UnpassableTerrain);
        }
        if tile.building_id.is_some() {
            return Err(BuildRejectionReason::OccupiedByBuilding);
        }
        if tile.flag_id.is_some() {
            return Err(BuildRejectionReason::OccupiedByFlag);
        }
        if matches!(
            tile.object,
            crate::types::MapObject::Stone { .. } | crate::types::MapObject::Tree { .. }
        ) {
            return Err(
                if matches!(tile.object, crate::types::MapObject::Stone { .. }) {
                    BuildRejectionReason::BlockedByStone
                } else {
                    BuildRejectionReason::BlockedByTree
                },
            );
        }

        // Keine zwei Fahnen direkt nebeneinander (klassisches Siedler-2-Abstandsgesetz).
        for (_, n) in map.neighbors(coord) {
            if let Some(nt) = map.tile(n)
                && nt.flag_id.is_some()
            {
                return Err(BuildRejectionReason::FlagSpaceBlocked);
            }
        }

        // Liegt das Feld mitten auf genau einem bestehenden Weg desselben Spielers? -> Weg teilen!
        let existing_roads: BTreeSet<RoadId> = tile.road_ids.iter().filter_map(|&r| r).collect();
        if existing_roads.len() > 1 {
            return Err(BuildRejectionReason::OccupiedByRoad);
        }
        if let Some(&rid) = existing_roads.iter().next() {
            let road = self
                .roads
                .get(&rid)
                .ok_or(BuildRejectionReason::OccupiedByRoad)?;
            if road.owner != owner {
                return Err(BuildRejectionReason::NotOwnedTerritory);
            }
            return Ok(Some(rid));
        }

        Ok(None)
    }

    /// Platziert eine Fahne (und teilt ggf. einen bestehenden Weg in zwei gueltige Abschnitte).
    /// Gibt `(neue_flag_id, Option<(alter_weg, neuer_weg_a, neuer_weg_b)>)` zurueck.
    #[allow(clippy::type_complexity)]
    pub fn place_flag(
        &mut self,
        map: &mut WorldMap,
        owner: PlayerId,
        coord: TileCoord,
    ) -> Result<(FlagId, Option<(RoadId, RoadId, RoadId)>), BuildRejectionReason> {
        let split_road = self.can_place_flag(map, owner, coord)?;

        let id = self.next_flag_id;
        self.next_flag_id += 1;

        let flag = Flag {
            id,
            owner,
            coord,
            wares: Vec::new(),
            roads: [None; 6],
            attached_building: None,
        };
        self.flags.insert(id, flag);
        if let Some(t) = map.tile_mut(coord) {
            t.flag_id = Some(id);
        }

        let split_info =
            split_road.map(|old_road_id| self.split_road_at_flag(map, old_road_id, id));

        map.recompute_build_sites_around(coord);
        Ok((id, split_info))
    }

    /// Platziert eine Gebaeudefahne (darf auch naeher stehen, falls das Gebaeude bereits validiert wurde).
    pub fn place_building_flag(
        &mut self,
        map: &mut WorldMap,
        owner: PlayerId,
        coord: TileCoord,
        building_id: u32,
    ) -> Result<FlagId, BuildRejectionReason> {
        let tile = map.tile(coord).ok_or(BuildRejectionReason::OutOfBounds)?;
        if let Some(existing_id) = tile.flag_id {
            if let Some(f) = self.flags.get_mut(&existing_id) {
                f.attached_building = Some(building_id);
            }
            return Ok(existing_id);
        }

        let split_road = tile.road_ids.iter().filter_map(|&r| r).next();

        let id = self.next_flag_id;
        self.next_flag_id += 1;
        let flag = Flag {
            id,
            owner,
            coord,
            wares: Vec::new(),
            roads: [None; 6],
            attached_building: Some(building_id),
        };
        self.flags.insert(id, flag);
        if let Some(t) = map.tile_mut(coord) {
            t.flag_id = Some(id);
        }
        if let Some(old_rid) = split_road {
            self.split_road_at_flag(map, old_rid, id);
        }
        map.recompute_build_sites_around(coord);
        Ok(id)
    }

    fn split_road_at_flag(
        &mut self,
        map: &mut WorldMap,
        old_road_id: RoadId,
        mid_flag_id: FlagId,
    ) -> (RoadId, RoadId, RoadId) {
        let old = self
            .roads
            .remove(&old_road_id)
            .expect("alter Weg existiert");
        self.detach_road_from_tiles_and_flags(map, &old);

        let mid_coord = self.flags[&mid_flag_id].coord;
        let split_idx = old
            .path
            .iter()
            .position(|&c| c == mid_coord)
            .expect("Fahne liegt auf Weg");

        let path_a = old.path[..=split_idx].to_vec();
        let path_b = old.path[split_idx..].to_vec();

        let road_a = self.insert_validated_road(map, old.owner, old.flag_a, mid_flag_id, path_a);
        let road_b = self.insert_validated_road(map, old.owner, mid_flag_id, old.flag_b, path_b);
        (old_road_id, road_a, road_b)
    }

    /// Erstellt eine Vorschau fuer eine geplante Wegstrecke ab `from_flag`.
    pub fn preview_road(
        &self,
        map: &WorldMap,
        owner: PlayerId,
        from_flag: FlagId,
        steps: &[Direction],
    ) -> RoadPreview {
        let Some(start) = self.flags.get(&from_flag) else {
            return RoadPreview {
                valid: false,
                path: Vec::new(),
                target_flag: None,
                rejection: Some(BuildRejectionReason::OutOfBounds),
            };
        };
        if start.owner != owner {
            return RoadPreview {
                valid: false,
                path: vec![start.coord],
                target_flag: None,
                rejection: Some(BuildRejectionReason::NotOwnedTerritory),
            };
        }
        if steps.is_empty() {
            return RoadPreview {
                valid: false,
                path: vec![start.coord],
                target_flag: None,
                rejection: Some(BuildRejectionReason::OutOfBounds),
            };
        }

        let mut path = vec![start.coord];
        let mut visited = BTreeSet::new();
        visited.insert(start.coord);
        let mut cur = start.coord;

        for (idx, &dir) in steps.iter().enumerate() {
            let Some(next) = map.neighbor(cur, dir) else {
                return RoadPreview {
                    valid: false,
                    path,
                    target_flag: None,
                    rejection: Some(BuildRejectionReason::OutOfBounds),
                };
            };
            if !visited.insert(next) {
                return RoadPreview {
                    valid: false,
                    path,
                    target_flag: None,
                    rejection: Some(BuildRejectionReason::OccupiedByRoad),
                };
            }
            if let Err(reason) = map.is_road_edge_valid(cur, next) {
                return RoadPreview {
                    valid: false,
                    path,
                    target_flag: None,
                    rejection: Some(reason),
                };
            }
            let nt = map.tile(next).unwrap();
            if nt.owner != Some(owner) {
                return RoadPreview {
                    valid: false,
                    path,
                    target_flag: None,
                    rejection: Some(BuildRejectionReason::NotOwnedTerritory),
                };
            }
            if nt.building_id.is_some() {
                return RoadPreview {
                    valid: false,
                    path,
                    target_flag: None,
                    rejection: Some(BuildRejectionReason::OccupiedByBuilding),
                };
            }
            let is_last = idx + 1 == steps.len();
            if !is_last {
                // Zwischenknoten duerfen keine andere Fahne, Strasse oder Baeume haben.
                if nt.flag_id.is_some() {
                    return RoadPreview {
                        valid: false,
                        path,
                        target_flag: None,
                        rejection: Some(BuildRejectionReason::OccupiedByFlag),
                    };
                }
                if nt.road_ids.iter().any(|r| r.is_some()) {
                    return RoadPreview {
                        valid: false,
                        path,
                        target_flag: None,
                        rejection: Some(BuildRejectionReason::OccupiedByRoad),
                    };
                }
                if matches!(nt.object, crate::types::MapObject::Tree { .. }) {
                    return RoadPreview {
                        valid: false,
                        path,
                        target_flag: None,
                        rejection: Some(BuildRejectionReason::BlockedByTree),
                    };
                }
            } else {
                // Endknoten muss entweder eine bestehende eigene Fahne sein oder eine neue Fahne erlauben.
                if let Some(target_fid) = nt.flag_id {
                    if self.flags.get(&target_fid).is_none_or(|f| f.owner != owner) {
                        return RoadPreview {
                            valid: false,
                            path,
                            target_flag: None,
                            rejection: Some(BuildRejectionReason::NotOwnedTerritory),
                        };
                    }
                    // Pruefen, ob Start- und Zielfahne diese Richtungs-Kante noch frei haben.
                    let first_dir = steps[0];
                    if start.roads[first_dir as usize].is_some() {
                        return RoadPreview {
                            valid: false,
                            path,
                            target_flag: Some(target_fid),
                            rejection: Some(BuildRejectionReason::OccupiedByRoad),
                        };
                    }
                    if self.flags[&target_fid].roads[dir.opposite() as usize].is_some() {
                        return RoadPreview {
                            valid: false,
                            path,
                            target_flag: Some(target_fid),
                            rejection: Some(BuildRejectionReason::OccupiedByRoad),
                        };
                    }
                    path.push(next);
                    return RoadPreview {
                        valid: true,
                        path,
                        target_flag: Some(target_fid),
                        rejection: None,
                    };
                } else {
                    if let Err(reason) = self.can_place_flag(map, owner, next) {
                        return RoadPreview {
                            valid: false,
                            path,
                            target_flag: None,
                            rejection: Some(reason),
                        };
                    }
                    let first_dir = steps[0];
                    if start.roads[first_dir as usize].is_some() {
                        return RoadPreview {
                            valid: false,
                            path,
                            target_flag: None,
                            rejection: Some(BuildRejectionReason::OccupiedByRoad),
                        };
                    }
                    path.push(next);
                    return RoadPreview {
                        valid: true,
                        path,
                        target_flag: None,
                        rejection: None,
                    };
                }
            }
            path.push(next);
            cur = next;
        }

        RoadPreview {
            valid: false,
            path,
            target_flag: None,
            rejection: Some(BuildRejectionReason::OutOfBounds),
        }
    }

    /// Baut eine gepruefte Strasse (erzeugt bei Bedarf automatisch die Zielfahne).
    pub fn build_road(
        &mut self,
        map: &mut WorldMap,
        owner: PlayerId,
        from_flag: FlagId,
        steps: &[Direction],
    ) -> Result<(RoadId, FlagId), BuildRejectionReason> {
        let preview = self.preview_road(map, owner, from_flag, steps);
        if !preview.valid {
            return Err(preview
                .rejection
                .unwrap_or(BuildRejectionReason::OutOfBounds));
        }

        let end_coord = *preview.path.last().unwrap();
        let to_flag = match preview.target_flag {
            Some(fid) => fid,
            None => self.place_flag(map, owner, end_coord)?.0,
        };

        let road_id = self.insert_validated_road(map, owner, from_flag, to_flag, preview.path);
        Ok((road_id, to_flag))
    }

    fn insert_validated_road(
        &mut self,
        map: &mut WorldMap,
        owner: PlayerId,
        flag_a: FlagId,
        flag_b: FlagId,
        path: Vec<TileCoord>,
    ) -> RoadId {
        let road_id = self.next_road_id;
        self.next_road_id += 1;

        for pair in path.windows(2) {
            let a = pair[0];
            let b = pair[1];
            if let Some(dir) = map.direction_between(a, b) {
                if let Some(ta) = map.tile_mut(a) {
                    ta.road_ids[dir as usize] = Some(road_id);
                }
                if let Some(tb) = map.tile_mut(b) {
                    tb.road_ids[dir.opposite() as usize] = Some(road_id);
                }
            }
        }

        if let Some(first_dir) = map.direction_between(path[0], path[1])
            && let Some(fa) = self.flags.get_mut(&flag_a)
        {
            fa.roads[first_dir as usize] = Some(road_id);
        }
        let n = path.len();
        if let Some(last_dir) = map.direction_between(path[n - 1], path[n - 2])
            && let Some(fb) = self.flags.get_mut(&flag_b)
        {
            fb.roads[last_dir as usize] = Some(road_id);
        }

        let is_waterway = path
            .iter()
            .skip(1)
            .take(path.len().saturating_sub(2))
            .any(|&c| {
                map.tile(c)
                    .is_some_and(|t| t.waterway_passable && t.terrain.is_water())
            });

        let seg = RoadSegment {
            id: road_id,
            owner,
            flag_a,
            flag_b,
            path: path.clone(),
            kind: if is_waterway {
                RoadKind::Waterway
            } else {
                RoadKind::Land
            },
            carrier: None,
            donkey_carrier: None,
            is_donkey_road: false,
            traffic_count: 0,
        };
        self.roads.insert(road_id, seg);

        for c in path {
            map.recompute_build_sites_around(c);
        }
        road_id
    }

    fn detach_road_from_tiles_and_flags(&mut self, map: &mut WorldMap, road: &RoadSegment) {
        for pair in road.path.windows(2) {
            let a = pair[0];
            let b = pair[1];
            if let Some(dir) = map.direction_between(a, b) {
                if let Some(ta) = map.tile_mut(a)
                    && ta.road_ids[dir as usize] == Some(road.id)
                {
                    ta.road_ids[dir as usize] = None;
                }
                if let Some(tb) = map.tile_mut(b)
                    && tb.road_ids[dir.opposite() as usize] == Some(road.id)
                {
                    tb.road_ids[dir.opposite() as usize] = None;
                }
            }
        }
        for fid in [road.flag_a, road.flag_b] {
            if let Some(flag) = self.flags.get_mut(&fid) {
                for slot in &mut flag.roads {
                    if *slot == Some(road.id) {
                        *slot = None;
                    }
                }
            }
        }
        for &c in &road.path {
            map.recompute_build_sites_around(c);
        }
    }

    /// Entfernt einen einzelnen Wegabschnitt.
    pub fn remove_road(&mut self, map: &mut WorldMap, road_id: RoadId) -> Option<RoadSegment> {
        let road = self.roads.remove(&road_id)?;
        self.detach_road_from_tiles_and_flags(map, &road);
        Some(road)
    }

    /// Entfernt eine Fahne inklusive aller angeschlossenen Wegabschnitte.
    /// Gebaeudefahnen duerfen nur zusammen mit dem Gebaeude entfernt werden (`allow_building_flag`).
    pub fn remove_flag(
        &mut self,
        map: &mut WorldMap,
        flag_id: FlagId,
        allow_building_flag: bool,
    ) -> Option<(Flag, Vec<RoadSegment>)> {
        let flag = self.flags.get(&flag_id)?;
        if flag.attached_building.is_some() && !allow_building_flag {
            return None;
        }
        let attached_roads: Vec<RoadId> = flag.roads.iter().filter_map(|&r| r).collect();
        let mut removed_roads = Vec::new();
        for rid in attached_roads {
            if let Some(r) = self.remove_road(map, rid) {
                removed_roads.push(r);
            }
        }
        let removed_flag = self.flags.remove(&flag_id)?;
        if let Some(t) = map.tile_mut(removed_flag.coord)
            && t.flag_id == Some(flag_id)
        {
            t.flag_id = None;
        }
        map.recompute_build_sites_around(removed_flag.coord);
        Some((removed_flag, removed_roads))
    }

    /// Deterministische kuerzeste Route zwischen zwei Fahnen (Dijkstra mit Tie-Breaker nach FlagId/RoadId).
    /// Gibt die Liste der zu durchlaufenden `(RoadId, naechste_FlagId)` zurueck.
    pub fn find_route(
        &self,
        start: FlagId,
        goal: FlagId,
        avoid_full_flags: bool,
    ) -> Option<Vec<(RoadId, FlagId)>> {
        if start == goal {
            return Some(Vec::new());
        }
        if !self.flags.contains_key(&start) || !self.flags.contains_key(&goal) {
            return None;
        }

        // Kosten-Tupel: (gesamtkosten, hop_count, flag_id) fuer 100% reproduzierbaren Tie-Breaker.
        let mut dist: BTreeMap<FlagId, (u32, u32)> = BTreeMap::new();
        let mut prev: BTreeMap<FlagId, (FlagId, RoadId)> = BTreeMap::new();
        let mut heap: BinaryHeap<Reverse<(u32, u32, FlagId)>> = BinaryHeap::new();

        dist.insert(start, (0, 0));
        heap.push(Reverse((0, 0, start)));

        while let Some(Reverse((cost, hops, u))) = heap.pop() {
            if u == goal {
                break;
            }
            if dist
                .get(&u)
                .is_some_and(|&(bc, bh)| (cost, hops) > (bc, bh))
            {
                continue;
            }
            let Some(flag) = self.flags.get(&u) else {
                continue;
            };
            // Sortiere ausgehende Strassen nach RoadId fuer deterministische Abarbeitung.
            let mut edges: Vec<(RoadId, FlagId, u32)> = flag
                .roads
                .iter()
                .filter_map(|&opt_rid| {
                    let rid = opt_rid?;
                    let road = self.roads.get(&rid)?;
                    let v = road.other_flag(u)?;
                    let mut weight = road.length().max(1) * 10;
                    // Eselstrassen erhalten einen Routing-Bonus (-30%), sodass Hauptrouten bevorzugt werden (#31)
                    if road.is_donkey_road {
                        weight = (weight * 7) / 10;
                    }
                    if avoid_full_flags && v != goal {
                        let v_wares = self.flags.get(&v).map_or(0, |f| f.wares.len());
                        if v_wares >= MAX_WARES_PER_FLAG {
                            weight += 600;
                        } else {
                            weight += (v_wares as u32) * 6;
                        }
                    }
                    Some((rid, v, weight))
                })
                .collect();
            edges.sort_by_key(|&(rid, v, _)| (v, rid));

            for (rid, v, w) in edges {
                let next_key = (cost.saturating_add(w), hops.saturating_add(1));
                let better = match dist.get(&v) {
                    None => true,
                    Some(&cur) => {
                        next_key < cur
                            || (next_key == cur
                                && prev
                                    .get(&v)
                                    .is_some_and(|&(pu, prid)| (u, rid) < (pu, prid)))
                    }
                };
                if better {
                    dist.insert(v, next_key);
                    prev.insert(v, (u, rid));
                    heap.push(Reverse((next_key.0, next_key.1, v)));
                }
            }
        }

        if !prev.contains_key(&goal) {
            return None;
        }
        let mut route = Vec::new();
        let mut cur = goal;
        while cur != start {
            let (p, rid) = prev[&cur];
            route.push((rid, cur));
            cur = p;
        }
        route.reverse();
        Some(route)
    }

    /// Bestimmt zusammenhaengende Teilnetze (Connected Components) eines Spielers.
    pub fn connected_components(&self, owner: PlayerId) -> Vec<Vec<FlagId>> {
        let mut visited = BTreeSet::new();
        let mut components = Vec::new();

        for (&fid, flag) in &self.flags {
            if flag.owner != owner || visited.contains(&fid) {
                continue;
            }
            let mut comp = Vec::new();
            let mut q = VecDeque::new();
            q.push_back(fid);
            visited.insert(fid);
            while let Some(u) = q.pop_front() {
                comp.push(u);
                if let Some(f) = self.flags.get(&u) {
                    for rid in f.roads.iter().flatten() {
                        if let Some(r) = self.roads.get(rid)
                            && let Some(v) = r.other_flag(u)
                            && visited.insert(v)
                        {
                            q.push_back(v);
                        }
                    }
                }
            }
            comp.sort();
            components.push(comp);
        }
        components
    }

    /// Hilfsfunktion fuer schnellen automatischen Wegbau zwischen zwei Koordinaten/Fahnen (z. B. fuer KI & Tests).
    pub fn find_ground_path_steps(
        &self,
        map: &WorldMap,
        owner: PlayerId,
        start_flag: FlagId,
        goal_coord: TileCoord,
    ) -> Option<Vec<Direction>> {
        let start = self.flags.get(&start_flag)?.coord;
        if start == goal_coord {
            return None;
        }
        let mut q = VecDeque::new();
        let mut prev: BTreeMap<TileCoord, (TileCoord, Direction)> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        q.push_back(start);
        seen.insert(start);

        while let Some(u) = q.pop_front() {
            if u == goal_coord {
                break;
            }
            for dir in Direction::ALL {
                let Some(v) = map.neighbor(u, dir) else {
                    continue;
                };
                if seen.contains(&v) {
                    continue;
                }
                if map.is_road_edge_valid(u, v).is_err() {
                    continue;
                }
                let Some(vt) = map.tile(v) else {
                    continue;
                };
                if vt.owner != Some(owner) || vt.building_id.is_some() {
                    continue;
                }
                if v != goal_coord {
                    if vt.flag_id.is_some()
                        || vt.road_ids.iter().any(|r| r.is_some())
                        || matches!(vt.object, crate::types::MapObject::Tree { .. })
                    {
                        continue;
                    }
                } else if u == start && self.flags[&start_flag].roads[dir as usize].is_some() {
                    continue;
                }
                if u == start && self.flags[&start_flag].roads[dir as usize].is_some() {
                    continue;
                }
                seen.insert(v);
                prev.insert(v, (u, dir));
                q.push_back(v);
            }
        }

        if !prev.contains_key(&goal_coord) {
            return None;
        }
        let mut steps = Vec::new();
        let mut cur = goal_coord;
        while cur != start {
            let (p, dir) = prev[&cur];
            steps.push(dir);
            cur = p;
        }
        steps.reverse();
        Some(steps)
    }

    /// Prueft Konsistenz von Fahnen, Strassen und Kartenverweisen (Invariante fuer Tests).
    pub fn verify_integrity(&self, map: &WorldMap) -> Result<(), String> {
        for (&fid, flag) in &self.flags {
            let t = map
                .tile(flag.coord)
                .ok_or_else(|| format!("Fahne {fid} ausserhalb der Karte"))?;
            if t.flag_id != Some(fid) {
                return Err(format!("Kartenfeld verweist nicht auf Fahne {fid}"));
            }
            for (dir_idx, opt_rid) in flag.roads.iter().enumerate() {
                if let Some(rid) = opt_rid {
                    let r = self
                        .roads
                        .get(rid)
                        .ok_or_else(|| format!("Fahne {fid} verweist auf fehlenden Weg {rid}"))?;
                    if r.flag_a != fid && r.flag_b != fid {
                        return Err(format!("Weg {rid} gehoert nicht zu Fahne {fid}"));
                    }
                    if t.road_ids[dir_idx] != Some(*rid) {
                        return Err(format!(
                            "Kartenkante an Fahne {fid} Richtung {dir_idx} stimmt nicht mit Weg {rid}"
                        ));
                    }
                }
            }
        }
        for (&rid, road) in &self.roads {
            if !self.flags.contains_key(&road.flag_a) || !self.flags.contains_key(&road.flag_b) {
                return Err(format!("Weg {rid} hat verwaiste Endfahne"));
            }
            if road.path.len() < 2 {
                return Err(format!("Weg {rid} zu kurz"));
            }
        }
        Ok(())
    }

    pub fn hash_into(&self, hasher: &mut StateHasher) {
        hasher.write_u32(self.next_flag_id);
        hasher.write_u32(self.next_road_id);
        for (&fid, f) in &self.flags {
            hasher.write_u32(fid);
            hasher.write_u8(f.owner);
            hasher.write_u16(f.coord.x);
            hasher.write_u16(f.coord.y);
            hasher.write_u32(f.wares.len() as u32);
            for &w in &f.wares {
                hasher.write_u32(w);
            }
        }
        for (&rid, r) in &self.roads {
            hasher.write_u32(rid);
            hasher.write_u32(r.flag_a);
            hasher.write_u32(r.flag_b);
            hasher.write_u32(r.carrier.unwrap_or(0));
            hasher.write_bool(r.is_donkey_road);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::LandscapeTheme;

    fn flat_owned_map() -> WorldMap {
        let mut map = WorldMap::new("Test", "test:flat", 20, 20, LandscapeTheme::Greenland);
        for t in &mut map.tiles {
            t.owner = Some(0);
        }
        map
    }

    #[test]
    fn road_preview_build_split_remove_and_components_stay_consistent() {
        let mut map = flat_owned_map();
        let mut net = RoadNetwork::new();

        let (f1, _) = net.place_flag(&mut map, 0, TileCoord::new(2, 10)).unwrap();
        let steps = vec![
            Direction::East,
            Direction::East,
            Direction::East,
            Direction::East,
        ];
        let preview = net.preview_road(&map, 0, f1, &steps);
        assert!(preview.valid);
        assert_eq!(preview.path.len(), 5);

        let (r1, f2) = net.build_road(&mut map, 0, f1, &steps).unwrap();
        net.verify_integrity(&map).unwrap();

        // Weg mit einer zusaetzlichen Fahne in der Mitte teilen (x=4, y=10)
        let (f_mid, split) = net.place_flag(&mut map, 0, TileCoord::new(4, 10)).unwrap();
        let (old_id, ra, rb) = split.expect("Weg muss geteilt werden");
        assert_eq!(old_id, r1);
        assert!(!net.roads.contains_key(&r1));
        assert!(net.roads.contains_key(&ra) && net.roads.contains_key(&rb));
        net.verify_integrity(&map).unwrap();

        let route = net.find_route(f1, f2, false).unwrap();
        assert_eq!(route, vec![(ra, f_mid), (rb, f2)]);

        // Abriss des zweiten Abschnitts erzeugt zwei getrennte Teilnetze
        net.remove_road(&mut map, rb).unwrap();
        assert!(net.find_route(f1, f2, false).is_none());
        let comps = net.connected_components(0);
        assert_eq!(comps.len(), 2);
        net.verify_integrity(&map).unwrap();
    }

    #[test]
    fn ring_dead_end_equal_paths_and_islands_are_deterministic() {
        let mut map = flat_owned_map();
        let mut net = RoadNetwork::new();

        // Ring mit zwei gleich langen Pfaden von A(4,6) nach C(8,6) ueber Nord und Sued
        let (fa, _) = net.place_flag(&mut map, 0, TileCoord::new(4, 6)).unwrap();
        let (_, fb_top) = net
            .build_road(
                &mut map,
                0,
                fa,
                &[Direction::NorthEast, Direction::East, Direction::East],
            )
            .unwrap();
        let (_, fc) = net
            .build_road(
                &mut map,
                0,
                fb_top,
                &[Direction::East, Direction::SouthEast],
            )
            .unwrap();
        let (_, fb_bot) = net
            .build_road(
                &mut map,
                0,
                fa,
                &[Direction::SouthEast, Direction::East, Direction::East],
            )
            .unwrap();
        net.build_road(
            &mut map,
            0,
            fb_bot,
            &[Direction::East, Direction::NorthEast],
        )
        .unwrap();
        // Sackgasse ab fc
        let (_, f_dead) = net
            .build_road(&mut map, 0, fc, &[Direction::East, Direction::East])
            .unwrap();
        // Getrennte Insel
        let (f_island, _) = net.place_flag(&mut map, 0, TileCoord::new(16, 16)).unwrap();

        let r1 = net.find_route(fa, fc, false).unwrap();
        let r2 = net.find_route(fa, fc, false).unwrap();
        assert_eq!(r1, r2);
        assert!(net.find_route(fa, f_dead, false).is_some());
        assert!(net.find_route(fa, f_island, false).is_none());
        net.verify_integrity(&map).unwrap();
    }
}
