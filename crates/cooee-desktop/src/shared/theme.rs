use super::lane::Lane;

/// The palette's colours as `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub background: u32,
    pub side: u32,
    pub card: u32,
    pub raised: u32,
    pub glass: u32,
    pub edge: u32,
    pub line: u32,
    pub foreground: u32,
    pub mute: u32,
    pub lead: u32,
    pub link: u32,
    pub green: u32,
    pub amber: u32,
    pub red: u32,
    pub cyan: u32,
    pub dark: bool,
}

impl Palette {
    pub(crate) const DARK: Self = Self {
        background: 0x14_1414,
        side: 0x1a_1a1a,
        card: 0x23_2323,
        raised: 0x30_3030,
        glass: 0x26_2626,
        edge: 0x38_3838,
        line: 0x26_2626,
        foreground: 0xf5_f5f5,
        mute: 0x9e_9e9e,
        lead: 0x1a_8cff,
        link: 0x1a_8cff,
        green: 0x30_d158,
        amber: 0xff_9f0a,
        red: 0xff_453a,
        cyan: 0x1a_8cff,
        dark: true,
    };

    pub(crate) const LIGHT: Self = Self {
        background: 0xfc_fcfc,
        side: 0xf6_f6f6,
        card: 0xef_efef,
        raised: 0xe4_e4e4,
        glass: 0xff_ffff,
        edge: 0xda_dada,
        line: 0xe8_e8e8,
        foreground: 0x14_1414,
        mute: 0x61_6161,
        lead: 0x00_62cc,
        link: 0x00_62cc,
        green: 0x18_7a33,
        amber: 0x99_5700,
        red: 0xd7_0015,
        cyan: 0x00_62cc,
        dark: false,
    };

    /// The palette for the system's appearance.
    #[must_use]
    pub const fn of(dark: bool) -> Self {
        if dark { Self::DARK } else { Self::LIGHT }
    }

    #[cfg(any(target_os = "macos", test))]
    #[must_use]
    pub(crate) const fn on_bubble(&self) -> u32 {
        if self.dark { 0xff_ffff } else { 0x14_1414 }
    }

    /// A lane's tone (`Palette.tone`): working cyan, needs amber, done green, failed red, idle mute.
    #[must_use]
    pub const fn tone(&self, lane: Lane) -> u32 {
        match lane {
            Lane::Working => self.cyan,
            Lane::Needs => self.amber,
            Lane::Done => self.green,
            Lane::Fail => self.red,
            Lane::Idle => self.mute,
        }
    }
}

#[cfg(any(target_os = "macos", test))]
impl Palette {
    pub(crate) fn preference(folder: &std::path::Path) -> Option<bool> {
        match std::fs::read_to_string(folder.join("appearance"))
            .ok()?
            .trim()
        {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        }
    }

    pub(crate) fn prefer(folder: &std::path::Path, dark: Option<bool>) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        let look: &[u8] = match dark {
            Some(true) => b"dark",
            Some(false) => b"light",
            None => b"system",
        };
        cooee_base::write_private(&folder.join("appearance"), look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_lane_has_the_palettes_tone() {
        let p = Palette::DARK;
        assert_eq!(p.tone(Lane::Needs), 0x00ff_9f0a);
        assert_eq!(p.tone(Lane::Fail), 0x00ff_453a);
        assert_eq!(p.tone(Lane::Idle), p.mute);
        assert_eq!(Palette::of(false).background, 0x00fc_fcfc);
    }

    #[test]
    fn the_saved_appearance_is_the_preference() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("cooee-appearance-{}", std::process::id()));
        assert_eq!(Palette::preference(&dir), None);
        Palette::prefer(&dir, Some(true))?;
        assert_eq!(Palette::preference(&dir), Some(true));
        Palette::prefer(&dir, Some(false))?;
        assert_eq!(Palette::preference(&dir), Some(false));
        Palette::prefer(&dir, None)?;
        assert_eq!(Palette::preference(&dir), None);
        std::fs::write(dir.join("appearance"), "sepia")?;
        assert_eq!(Palette::preference(&dir), None);
        std::fs::remove_dir_all(dir)
    }
}
