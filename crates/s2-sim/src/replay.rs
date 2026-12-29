//! Deterministische Replay-Aufzeichnung & Lockstep-Mehrspieler-Protokoll (Issues #31 & #49).

use crate::Simulation;
use crate::map::WorldMap;
use crate::scenario::FreePlayConfig;
use crate::types::{PlayerCommand, PlayerId, ScheduledCommand};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Vollstaendige Replay-Datei fuer bit-identische Wiederholungen (Nativ == WASM, #31).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayFile {
    pub schema_version: u32,
    pub map_source_id: String,
    pub config: FreePlayConfig,
    pub commands: Vec<ScheduledCommand>,
    pub final_tick: u64,
    pub final_hash: u64,
}

impl ReplayFile {
    pub fn capture(sim: &Simulation, config: FreePlayConfig) -> Self {
        Self {
            schema_version: 1,
            map_source_id: sim.map.source_id.clone(),
            config,
            commands: sim.command_log.clone(),
            final_tick: sim.tick,
            final_hash: sim.state_hash(),
        }
    }

    /// Spielt ein Replay ab Tick 0 neu ab und prueft den 64-Bit-Zustandshash exakt.
    pub fn verify(&self, map: WorldMap) -> Result<u64, String> {
        let mut sim = Simulation::new(map, self.config.clone())?;
        for sc in &self.commands {
            sim.submit_command(sc.player, sc.command.clone(), Some(sc.tick));
        }
        sim.step_many(self.final_tick);
        let h = sim.state_hash();
        if h != self.final_hash {
            return Err(format!(
                "Replay-Desync bei Tick {}: erwartet {:016x}, erhalten {:016x}",
                self.final_tick, self.final_hash, h
            ));
        }
        Ok(h)
    }
}

/// Eine deterministische Lockstep-Runde (mehrere Ticks pro Netzwerkpaket, Issue #49).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockstepTurnPacket {
    pub turn_index: u64,
    pub player: PlayerId,
    pub commands: Vec<PlayerCommand>,
    /// Zustandshash zu Beginn der Runde fuer sofortige Desync-Erkennung!
    pub state_hash_hex: String,
}

/// Deterministische Lockstep-Sitzung fuer 2–7 Browser-Spieler (WebRTC/WebSocket-agnostisch).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockstepSession {
    pub ticks_per_turn: u64,
    pub current_turn: u64,
    pub participants: Vec<PlayerId>,
    pub received: BTreeMap<(u64, PlayerId), LockstepTurnPacket>,
    pub desync_detected: Option<String>,
}

impl LockstepSession {
    pub fn new(participants: Vec<PlayerId>, ticks_per_turn: u64) -> Self {
        Self {
            ticks_per_turn: ticks_per_turn.max(1),
            current_turn: 0,
            participants,
            received: BTreeMap::new(),
            desync_detected: None,
        }
    }

    pub fn submit_packet(&mut self, packet: LockstepTurnPacket) {
        self.received
            .insert((packet.turn_index, packet.player), packet);
    }

    pub fn turn_ready(&self, turn: u64) -> bool {
        self.participants
            .iter()
            .all(|&pid| self.received.contains_key(&(turn, pid)))
    }

    /// Fuehrt die aktuelle Lockstep-Runde aus, sobald alle Teilnehmer-Pakete vorliegen,
    /// und prueft alle Hashwerte auf Desync.
    pub fn try_advance_turn(&mut self, sim: &mut Simulation) -> Result<bool, String> {
        let turn = self.current_turn;
        if !self.turn_ready(turn) {
            return Ok(false);
        }

        let mut packets = Vec::new();
        for &pid in &self.participants {
            if let Some(p) = self.received.remove(&(turn, pid)) {
                packets.push(p);
            }
        }

        // Desync-Pruefung ueber alle Teilnehmer-Hashes
        if let Some(first) = packets.first() {
            for other in &packets[1..] {
                if other.state_hash_hex != first.state_hash_hex {
                    let msg = format!(
                        "Lockstep-Desync in Runde {turn}: Spieler {} ({}) != Spieler {} ({})",
                        first.player, first.state_hash_hex, other.player, other.state_hash_hex
                    );
                    self.desync_detected = Some(msg.clone());
                    return Err(msg);
                }
            }
        }

        let target_tick = sim.tick;
        for pkt in packets {
            for cmd in pkt.commands {
                sim.submit_command(pkt.player, cmd, Some(target_tick));
            }
        }
        sim.step_many(self.ticks_per_turn);
        self.current_turn += 1;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BuildingKind, TileCoord};

    #[test]
    fn replay_50000_ticks_is_bit_identical() {
        let cfg = FreePlayConfig::standalone_demo();
        let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg.clone()).unwrap();
        sim.submit_command(
            0,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::Woodcutter,
                at: TileCoord::new(8, 15),
            },
            Some(5),
        );
        sim.step_many(50_000);
        let replay = ReplayFile::capture(&sim, cfg);
        let verified = replay.verify(WorldMap::builtin_demo_map()).unwrap();
        assert_eq!(verified, replay.final_hash);
    }

    #[test]
    fn lockstep_two_peers_stay_synced_and_detect_desync() {
        let cfg = FreePlayConfig::local_two_player(4242);
        let mut sim_a = Simulation::new(WorldMap::builtin_demo_map(), cfg.clone()).unwrap();
        let mut sim_b = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();

        let mut lock_a = LockstepSession::new(vec![0, 1], 10);
        let mut lock_b = LockstepSession::new(vec![0, 1], 10);

        for turn in 0..5 {
            let p0 = LockstepTurnPacket {
                turn_index: turn,
                player: 0,
                commands: if turn == 0 {
                    vec![PlayerCommand::PlaceFlag {
                        at: TileCoord::new(9, 15),
                    }]
                } else {
                    vec![]
                },
                state_hash_hex: format!("{:016x}", sim_a.state_hash()),
            };
            let p1 = LockstepTurnPacket {
                turn_index: turn,
                player: 1,
                commands: if turn == 0 {
                    vec![PlayerCommand::PlaceFlag {
                        at: TileCoord::new(24, 15),
                    }]
                } else {
                    vec![]
                },
                state_hash_hex: format!("{:016x}", sim_b.state_hash()),
            };
            lock_a.submit_packet(p0.clone());
            lock_a.submit_packet(p1.clone());
            lock_b.submit_packet(p0);
            lock_b.submit_packet(p1);

            assert!(lock_a.try_advance_turn(&mut sim_a).unwrap());
            assert!(lock_b.try_advance_turn(&mut sim_b).unwrap());
            assert_eq!(sim_a.state_hash(), sim_b.state_hash());
        }

        // Bewusster Desync wird sofort erkannt!
        lock_a.submit_packet(LockstepTurnPacket {
            turn_index: 5,
            player: 0,
            commands: vec![],
            state_hash_hex: "aaaaaaaaaaaaaaaa".into(),
        });
        lock_a.submit_packet(LockstepTurnPacket {
            turn_index: 5,
            player: 1,
            commands: vec![],
            state_hash_hex: "bbbbbbbbbbbbbbbb".into(),
        });
        assert!(lock_a.try_advance_turn(&mut sim_a).is_err());
        assert!(lock_a.desync_detected.is_some());
    }
}
