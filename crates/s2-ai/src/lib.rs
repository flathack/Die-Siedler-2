//! Deterministic computer opponent AI (`s2-ai`).

use s2_sim::{step_toroidal, HexDir, SimCommand, SimWorld};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiController {
    pub player_id: u8,
    pub decision_interval_ticks: u32,
}

impl AiController {
    pub const fn new(player_id: u8) -> Self {
        Self {
            player_id,
            decision_interval_ticks: 40,
        }
    }

    pub fn poll_commands(&self, world: &SimWorld) -> Vec<SimCommand> {
        let mut cmds = Vec::new();
        if !world
            .tick
            .is_multiple_of(self.decision_interval_ticks as u64)
        {
            return cmds;
        }
        if let Some(&(_, _, hq)) = world
            .hq_nodes
            .iter()
            .find(|&&(pid, _, _)| pid == self.player_id)
        {
            let dir_idx = ((world.tick / (self.decision_interval_ticks as u64)) % 6) as usize;
            let step1 = step_toroidal(hq, HexDir::ALL[dir_idx], world.width, world.height);
            let step2 = step_toroidal(step1, HexDir::ALL[dir_idx], world.width, world.height);
            if !world.flags[step2.index(world.width)] {
                cmds.push(SimCommand::PlaceFlag {
                    player: self.player_id,
                    node: step2,
                });
            }
        }
        cmds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_emits_deterministic_expansion_commands() {
        let world = SimWorld::generate_standalone_island(64, 64, 7);
        let ai = AiController::new(1);
        let cmds = ai.poll_commands(&world);
        assert_eq!(cmds.len(), 1);
    }
}
