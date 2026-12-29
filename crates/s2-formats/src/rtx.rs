//! `.RTX` campaign and scenario mission script parser (`MIS_0000..0009.RTX`, `MIS_1000..1019.RTX`).

use crate::cp437::decode_cp437;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RtxHousePlacement {
    pub player: u8,
    pub building_id: u16,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RtxComputerPlayer {
    pub slot: u8,
    pub personality_or_face: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RtxMission {
    pub title_comment: Option<String>,
    pub map_id: Option<u16>,
    pub bob_set: Option<u8>,
    pub mission_text_id: Option<u16>,
    pub max_players: Option<u8>,
    pub max_humans: Option<u8>,
    pub hq_positions: Vec<(u16, u16)>,
    pub computer_players: Vec<RtxComputerPlayer>,
    pub alliances: Vec<(u8, u8)>,
    pub initial_houses: Vec<RtxHousePlacement>,
    /// `(player, ware_id, quantity)`
    pub initial_wares: Vec<(u8, u16, u16)>,
    /// `(player, job_id, quantity)`
    pub initial_people: Vec<(u8, u16, u16)>,
    /// `(species, count, x, y)`
    pub initial_animals: Vec<(u8, u8, u16, u16)>,
    /// Unlocked next chapter / portal coordinates or harbor rules
    pub raw_directives: Vec<(String, Vec<i32>)>,
}

impl RtxMission {
    pub fn parse(bytes: &[u8]) -> Self {
        let text = decode_cp437(bytes, false);
        let mut out = Self::default();
        let mut active_player = 0u8;

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(comment) = line.strip_prefix('#') {
                let c = comment.trim().trim_matches('-').trim();
                if !c.is_empty() && out.title_comment.is_none() {
                    out.title_comment = Some(c.to_string());
                }
                continue;
            }
            if line.starts_with('[') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('!') {
                let rest = rest.split('#').next().unwrap_or(rest).trim();
                let mut parts = rest.split(|c: char| c.is_whitespace() || c == ',');
                let Some(cmd) = parts.next() else {
                    continue;
                };
                let cmd_upper = cmd.to_ascii_uppercase();
                let nums: Vec<i32> = parts
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse::<i32>().ok())
                    .collect();

                match cmd_upper.as_str() {
                    "GLOBAL_SET_MAP" if !nums.is_empty() => {
                        out.map_id = Some(nums[0].max(0) as u16);
                    }
                    "GLOBAL_SET_BOBS" if !nums.is_empty() => {
                        out.bob_set = Some(nums[0].max(0) as u8);
                    }
                    "LOAD_MISSION_TEXTS" if !nums.is_empty() => {
                        out.mission_text_id = Some(nums[0].max(0) as u16);
                    }
                    "FM_MAX_PLAYER" if !nums.is_empty() => {
                        out.max_players = Some(nums[0].max(0) as u8);
                    }
                    "FM_MAX_HUMAN" if !nums.is_empty() => {
                        out.max_humans = Some(nums[0].max(0) as u8);
                    }
                    "FM_HQ_POS" if nums.len() >= 2 => {
                        out.hq_positions
                            .push((nums[0].max(0) as u16, nums[1].max(0) as u16));
                    }
                    "GLOBAL_ADD_COMPUTER_PLAYER" if nums.len() >= 2 => {
                        out.computer_players.push(RtxComputerPlayer {
                            slot: nums[0].max(0) as u8,
                            personality_or_face: nums[1].max(0) as u8,
                        });
                    }
                    "GLOBAL_SET_COMPUTER_ALLIANCE" if nums.len() >= 2 => {
                        out.alliances
                            .push((nums[0].max(0) as u8, nums[1].max(0) as u8));
                    }
                    "SET_ACT_PLAYER" if !nums.is_empty() => {
                        active_player = nums[0].max(0) as u8;
                    }
                    "SET_HOUSE" if nums.len() >= 3 => {
                        out.initial_houses.push(RtxHousePlacement {
                            player: active_player,
                            building_id: nums[0].max(0) as u16,
                            x: nums[1].max(0) as u16,
                            y: nums[2].max(0) as u16,
                        });
                    }
                    "ADD_WARE" if nums.len() >= 2 => {
                        out.initial_wares.push((
                            active_player,
                            nums[0].max(0) as u16,
                            nums[1].max(0) as u16,
                        ));
                    }
                    "ADD_PEOPLE" | "ADD_JOB" if nums.len() >= 2 => {
                        out.initial_people.push((
                            active_player,
                            nums[0].max(0) as u16,
                            nums[1].max(0) as u16,
                        ));
                    }
                    "ADD_ANIMAL" if nums.len() >= 4 => {
                        out.initial_animals.push((
                            nums[0].max(0) as u8,
                            nums[1].max(0) as u8,
                            nums[2].max(0) as u16,
                            nums[3].max(0) as u16,
                        ));
                    }
                    _ => {}
                }

                out.raw_directives.push((cmd_upper, nums));
            }
        }

        out
    }
}
