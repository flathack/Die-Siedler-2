//! The four Settlers II nations with distinct architecture IDs and palettes,
//! while sharing an identical economic balance.

use crate::building::{BUILDING_KIND_COUNT, BuildingKind};
use crate::world::Nation;
use serde::{Deserialize, Serialize};

pub const NATION_COUNT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArchitecturalStyle {
    Roman,
    Viking,
    Nubian,
    Asian,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NationPalette {
    /// Wall/base RGB in 0..=255.
    pub wall_rgb: [u8; 3],
    /// Roof/primary accent RGB in 0..=255.
    pub roof_rgb: [u8; 3],
    /// Trim/banner RGB in 0..=255.
    pub accent_rgb: [u8; 3],
}

impl Nation {
    pub const ALL: [Nation; NATION_COUNT] = [
        Nation::Romans,
        Nation::Vikings,
        Nation::Nubians,
        Nation::Asians,
    ];

    pub const fn name_de(self) -> &'static str {
        match self {
            Nation::Romans => "Römer",
            Nation::Vikings => "Wikinger",
            Nation::Nubians => "Nubier",
            Nation::Asians => "Asiaten",
        }
    }

    pub const fn style(self) -> ArchitecturalStyle {
        match self {
            Nation::Romans => ArchitecturalStyle::Roman,
            Nation::Vikings => ArchitecturalStyle::Viking,
            Nation::Nubians => ArchitecturalStyle::Nubian,
            Nation::Asians => ArchitecturalStyle::Asian,
        }
    }

    /// Unique architecture ID for `kind` owned by this nation (128 distinct IDs total).
    #[inline]
    pub const fn architecture_id(self, kind: BuildingKind) -> u16 {
        (self as u16) * (BUILDING_KIND_COUNT as u16) + (kind as u16)
    }

    pub const fn palette(self) -> NationPalette {
        match self {
            Nation::Romans => NationPalette {
                wall_rgb: [206, 196, 170],
                roof_rgb: [176, 58, 38],
                accent_rgb: [226, 188, 82],
            },
            Nation::Vikings => NationPalette {
                wall_rgb: [126, 106, 82],
                roof_rgb: [66, 92, 120],
                accent_rgb: [196, 168, 118],
            },
            Nation::Nubians => NationPalette {
                wall_rgb: [212, 176, 118],
                roof_rgb: [158, 96, 54],
                accent_rgb: [94, 156, 150],
            },
            Nation::Asians => NationPalette {
                wall_rgb: [188, 170, 138],
                roof_rgb: [56, 102, 78],
                accent_rgb: [214, 158, 64],
            },
        }
    }
}
