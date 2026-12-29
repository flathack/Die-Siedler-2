//! Exact Settlers II (v1.51) hex-triangle building site calculator (`Bauplatzberechnung`).

use crate::hex::{HexDir, HexNode, step_toroidal};
use crate::world::{BiomeKind, SimWorld};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum TerrainSiteClass {
    Buildable = 0,
    Mineable = 1,
    FlagOnly = 2,
    Water = 3,
    Impassable = 4,
}

impl BiomeKind {
    #[inline]
    pub const fn site_class(self) -> TerrainSiteClass {
        match self {
            BiomeKind::Meadow
            | BiomeKind::FlowerMeadow
            | BiomeKind::Steppe
            | BiomeKind::MountainMeadow => TerrainSiteClass::Buildable,
            BiomeKind::MountainRock => TerrainSiteClass::Mineable,
            BiomeKind::SandBeach => TerrainSiteClass::FlagOnly,
            BiomeKind::DeepWater | BiomeKind::ShallowWater => TerrainSiteClass::Water,
            BiomeKind::SnowPeak | BiomeKind::Swamp | BiomeKind::Lava => {
                TerrainSiteClass::Impassable
            }
        }
    }
}

/// Settlers II building site classification for a hex vertex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum BuildingSite {
    None = 0,
    Flag = 1,
    Mine = 2,
    Hut = 3,
    House = 4,
    Castle = 5,
    Harbor = 6,
}

impl BuildingSite {
    #[inline]
    pub const fn can_place_flag(self) -> bool {
        !matches!(self, BuildingSite::None)
    }

    #[inline]
    pub const fn can_place_mine(self) -> bool {
        matches!(self, BuildingSite::Mine)
    }

    #[inline]
    pub const fn can_place_hut(self) -> bool {
        matches!(
            self,
            BuildingSite::Hut | BuildingSite::House | BuildingSite::Castle | BuildingSite::Harbor
        )
    }

    #[inline]
    pub const fn can_place_house(self) -> bool {
        matches!(
            self,
            BuildingSite::House | BuildingSite::Castle | BuildingSite::Harbor
        )
    }

    #[inline]
    pub const fn can_place_castle(self) -> bool {
        matches!(self, BuildingSite::Castle | BuildingSite::Harbor)
    }

    #[inline]
    pub const fn can_place_harbor(self) -> bool {
        matches!(self, BuildingSite::Harbor)
    }
}

/// Return the 6 triangles meeting at `node` in clockwise order:
/// `[tri_up(NW), tri_down(NW), tri_up(NE), tri_down(node), tri_up(node), tri_down(W)]`.
#[inline]
pub fn incident_triangles(world: &SimWorld, node: HexNode) -> [BiomeKind; 6] {
    let w = world.width;
    let h = world.height;
    let nw = step_toroidal(node, HexDir::NorthWest, w, h);
    let ne = step_toroidal(node, HexDir::NorthEast, w, h);
    let west = step_toroidal(node, HexDir::West, w, h);

    [
        world.tri_up[nw.index(w)],
        world.tri_down[nw.index(w)],
        world.tri_up[ne.index(w)],
        world.tri_down[node.index(w)],
        world.tri_up[node.index(w)],
        world.tri_down[west.index(w)],
    ]
}

#[inline]
fn node_has_blocking_structure_or_granite(world: &SimWorld, node: HexNode) -> bool {
    let idx = node.index(world.width);
    if world.flags[idx] || world.granite[idx] > 0 {
        return true;
    }
    world.hq_nodes.iter().any(|&(_, _, hq)| hq == node)
}

#[inline]
fn node_has_building(world: &SimWorld, node: HexNode) -> bool {
    world.hq_nodes.iter().any(|&(_, _, hq)| hq == node)
}

/// Check if a standalone Flag can be placed at `node` (or if `allow_existing_unattached_flag` is true
/// for a building checking its `SouthEast` entrance flag node).
pub fn can_host_flag(
    world: &SimWorld,
    node: HexNode,
    for_player: Option<u8>,
    allow_existing_unattached_flag: bool,
) -> bool {
    let w = world.width;
    let h = world.height;
    if node.x == 0 || node.y == 0 || node.x + 1 >= w || node.y + 1 >= h {
        return false;
    }
    let idx = node.index(w);

    if let Some(pid) = for_player
        && !world.territory_owner.is_empty()
        && (world.territory_owner[idx] != Some(pid) || world.border_stones[idx])
    {
        return false;
    }

    if world.granite[idx] > 0 || node_has_building(world, node) {
        return false;
    }

    if world.flags[idx] {
        if !allow_existing_unattached_flag {
            return false;
        }
        // Existing flag at SE(building) is allowed ONLY if no building at NW(flag) already owns it!
        let nw = step_toroidal(node, HexDir::NorthWest, w, h);
        if node_has_building(world, nw) {
            return false;
        }
    } else {
        // Minimum spacing of 2 edges between any two flags
        for dir in HexDir::ALL {
            let nb = step_toroidal(node, dir, w, h);
            if world.flags[nb.index(w)] {
                return false;
            }
        }
    }

    // Terrain check: at least 1 walkable triangle, 0 deadly Lava/Swamp triangles, max slope <= 5
    let tris = incident_triangles(world, node);
    let mut walkable_count = 0usize;
    for t in tris {
        if matches!(t, BiomeKind::Lava | BiomeKind::Swamp) {
            return false;
        }
        if matches!(
            t.site_class(),
            TerrainSiteClass::Buildable | TerrainSiteClass::Mineable | TerrainSiteClass::FlagOnly
        ) {
            walkable_count += 1;
        }
    }
    if walkable_count == 0 {
        return false;
    }

    let hc = world.heights[idx] as i32;
    for dir in HexDir::ALL {
        let nb = step_toroidal(node, dir, w, h);
        let hn = world.heights[nb.index(w)] as i32;
        if (hc - hn).abs() > 5 {
            return false;
        }
    }

    true
}

/// Compute exact Settlers II `BuildingSite` quality at `node` (filtered by `for_player` territory if `Some`).
pub fn evaluate_site(world: &SimWorld, node: HexNode, for_player: Option<u8>) -> BuildingSite {
    let w = world.width;
    let h = world.height;
    if node.x == 0 || node.y == 0 || node.x + 1 >= w || node.y + 1 >= h {
        return BuildingSite::None;
    }
    let idx = node.index(w);

    if let Some(pid) = for_player
        && !world.territory_owner.is_empty()
        && (world.territory_owner[idx] != Some(pid) || world.border_stones[idx])
    {
        return BuildingSite::None;
    }

    if node_has_blocking_structure_or_granite(world, node) {
        return BuildingSite::None;
    }

    let flag_ok = can_host_flag(world, node, for_player, false);

    // Check basic node terrain safety (no Lava/Swamp, slope <= 5) so buildings can also attach
    // to an already-placed unattached flag at SE(node) even when `flag_ok` at `node` is false!
    let tris = incident_triangles(world, node);
    if tris
        .iter()
        .any(|t| matches!(t, BiomeKind::Lava | BiomeKind::Swamp))
    {
        return BuildingSite::None;
    }

    let hc = world.heights[idx] as i32;
    let mut max_dh_ring1 = 0i32;
    for dir in HexDir::ALL {
        let nb = step_toroidal(node, dir, w, h);
        let dh = (hc - (world.heights[nb.index(w)] as i32)).abs();
        if dh > max_dh_ring1 {
            max_dh_ring1 = dh;
        }
    }
    if max_dh_ring1 > 5 {
        return BuildingSite::None;
    }

    let fallback = if flag_ok {
        BuildingSite::Flag
    } else {
        BuildingSite::None
    };

    // Any building/mine at `node` requires a valid entrance flag at `SE(node)`
    // (either newly placeable OR an existing unattached road flag!) and no adjacent building.
    let se = step_toroidal(node, HexDir::SouthEast, w, h);
    if !can_host_flag(world, se, for_player, true) {
        return fallback;
    }
    for dir in HexDir::ALL {
        let nb = step_toroidal(node, dir, w, h);
        if node_has_building(world, nb) {
            return fallback;
        }
        if dir != HexDir::SouthEast && world.flags[nb.index(w)] {
            return fallback;
        }
    }

    let h_se = world.heights[se.index(w)] as i32;
    // Entrance flag cannot be > 1 step higher than building floor, nor > 3 steps lower
    if (h_se - hc) > 1 || (hc - h_se) > 3 {
        return fallback;
    }

    // 1. Check Coastal Harbor spot first (`harbor_spots[idx]` + touches both Buildable land & Water)
    if world.harbor_spots[idx] && max_dh_ring1 <= 3 {
        let buildable_tris = tris
            .iter()
            .filter(|t| t.site_class() == TerrainSiteClass::Buildable)
            .count();
        let touches_water = HexDir::ALL.iter().any(|&d| {
            let nb = step_toroidal(node, d, w, h);
            incident_triangles(world, nb)
                .iter()
                .any(|t| t.site_class() == TerrainSiteClass::Water)
        });
        if buildable_tris >= 2 && touches_water {
            return BuildingSite::Harbor;
        }
    }

    // 2. Check Mine site: all 6 incident triangles must be `Mineable` (`MountainRock`) and `max_dh_ring1 <= 5`
    if tris
        .iter()
        .all(|t| t.site_class() == TerrainSiteClass::Mineable)
        && max_dh_ring1 <= 5
    {
        return BuildingSite::Mine;
    }

    // 3. Civil / Military Buildings (`Hut`, `House`, `Castle`): all 6 incident triangles must be `Buildable`
    if !tris
        .iter()
        .all(|t| t.site_class() == TerrainSiteClass::Buildable)
    {
        return fallback;
    }

    if max_dh_ring1 > 3 {
        return fallback;
    }

    // Medium (`House`) & Large (`Castle`) footprint checks on upper neighbors (`W`, `NW`, `NE`)
    let upper_dirs = [HexDir::West, HexDir::NorthWest, HexDir::NorthEast];
    let upper_clear_for_house = upper_dirs.iter().all(|&d| {
        let u = step_toroidal(node, d, w, h);
        let u_idx = u.index(w);
        !world.flags[u_idx] && world.granite[u_idx] == 0 && !node_has_building(world, u)
    });

    if !upper_clear_for_house {
        return BuildingSite::Hut;
    }

    // Castle additionally requires gentler slope (`max_dh_ring1 <= 2`), no trees on `W/NW/NE`,
    // and ring-2 outer neighbors around `W/NW/NE` within `|dh| <= 3` so flatteners won't tear cliffs!
    let castle_ok = max_dh_ring1 <= 2
        && upper_dirs.iter().all(|&d| {
            let u = step_toroidal(node, d, w, h);
            let u_idx = u.index(w);
            if world.tree_age[u_idx] > 0 {
                return false;
            }
            HexDir::ALL.iter().all(|&d2| {
                let r2 = step_toroidal(u, d2, w, h);
                (hc - (world.heights[r2.index(w)] as i32)).abs() <= 3
            })
        });

    if castle_ok {
        BuildingSite::Castle
    } else {
        BuildingSite::House
    }
}

/// Recomputes `world.building_sites` across the entire map.
pub fn recompute_all_sites(world: &mut SimWorld, for_player: Option<u8>) {
    let w = world.width;
    let h = world.height;
    let total = (w as usize) * (h as usize);
    let mut sites = vec![BuildingSite::None; total];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let node = HexNode::new(x, y);
            sites[node.index(w)] = evaluate_site(world, node, for_player);
        }
    }
    world.building_sites = sites;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_meadow_yields_castle_and_flag_placement_enforces_spacing() {
        let mut world = SimWorld::generate_standalone_island(48, 48, 12345);
        // Flatten a clean 7x7 meadow patch around (20, 20)
        for y in 17..=23u16 {
            for x in 17..=23u16 {
                let idx = HexNode::new(x, y).index(world.width);
                world.heights[idx] = 8;
                world.tri_up[idx] = BiomeKind::Meadow;
                world.tri_down[idx] = BiomeKind::Meadow;
                world.tree_age[idx] = 0;
                world.granite[idx] = 0;
                world.flags[idx] = false;
            }
        }
        recompute_all_sites(&mut world, None);

        let center = HexNode::new(20, 20);
        assert_eq!(
            world.building_sites[center.index(world.width)],
            BuildingSite::Castle
        );

        // Place a flag at (20, 20): immediate neighbors must no longer allow flags!
        world.flags[center.index(world.width)] = true;
        recompute_all_sites(&mut world, None);
        assert_eq!(
            world.building_sites[center.index(world.width)],
            BuildingSite::None
        );
        for dir in HexDir::ALL {
            let nb = step_toroidal(center, dir, world.width, world.height);
            // Note: NW(center) CAN still build a building whose entrance flag attaches to `center`!
            if dir != HexDir::NorthWest {
                assert_eq!(
                    world.building_sites[nb.index(world.width)],
                    BuildingSite::None,
                    "neighbor {dir:?} must not allow an adjacent flag"
                );
            } else {
                assert!(
                    world.building_sites[nb.index(world.width)].can_place_hut(),
                    "NW of an unattached flag can attach a building to that flag"
                );
            }
        }
    }

    #[test]
    fn mountain_rock_yields_mine_and_steep_cliff_blocks_buildings() {
        let mut world = SimWorld::generate_standalone_island(48, 48, 77);
        for y in 17..=23u16 {
            for x in 17..=23u16 {
                let idx = HexNode::new(x, y).index(world.width);
                world.heights[idx] = 18;
                world.tri_up[idx] = BiomeKind::MountainRock;
                world.tri_down[idx] = BiomeKind::MountainRock;
                world.tree_age[idx] = 0;
                world.granite[idx] = 0;
                world.flags[idx] = false;
            }
        }
        recompute_all_sites(&mut world, None);
        let m_node = HexNode::new(20, 20);
        assert_eq!(
            world.building_sites[m_node.index(world.width)],
            BuildingSite::Mine
        );

        // Make a steep cliff (dh = 7 > 5): must drop to None
        world.heights[m_node.index(world.width)] = 26;
        recompute_all_sites(&mut world, None);
        assert_eq!(
            world.building_sites[m_node.index(world.width)],
            BuildingSite::None
        );
    }

    #[test]
    fn coastal_harbor_flag_spot_yields_harbor_site() {
        let mut world = SimWorld::generate_standalone_island(48, 48, 55);
        for y in 18..=22u16 {
            for x in 18..=22u16 {
                let idx = HexNode::new(x, y).index(world.width);
                world.heights[idx] = 3;
                world.tri_up[idx] = if y >= 21 {
                    BiomeKind::ShallowWater
                } else {
                    BiomeKind::Meadow
                };
                world.tri_down[idx] = if y >= 21 {
                    BiomeKind::ShallowWater
                } else {
                    BiomeKind::Meadow
                };
                world.tree_age[idx] = 0;
                world.granite[idx] = 0;
                world.flags[idx] = false;
            }
        }
        let harbor_node = HexNode::new(20, 20);
        world.harbor_spots[harbor_node.index(world.width)] = true;
        recompute_all_sites(&mut world, None);
        assert_eq!(
            world.building_sites[harbor_node.index(world.width)],
            BuildingSite::Harbor
        );
    }
}
