use std::path::Path;

use cooee_core::{
    Config, Shed,
    agents::{self, Agent, route::Purpose},
    chief, provider,
};

use super::{Setup, step};

macro_rules! sample {
    ($id:literal $(, $extra:literal)*) => {
        ($id, &[
            ("agent.toml", include_str!(concat!("../../samples/agents/", $id, "/agent.toml"))),
            ("CHARACTER.md", include_str!(concat!("../../samples/agents/", $id, "/CHARACTER.md"))),
            ("INSTRUCTIONS.md", include_str!(concat!("../../samples/agents/", $id, "/INSTRUCTIONS.md"))),
            ("memory.md", include_str!(concat!("../../samples/agents/", $id, "/memory.md"))),
            $(($extra, include_str!(concat!("../../samples/agents/", $id, "/", $extra))),)*
        ])
    };
}

/// A built-in sample persona: its id and its files, each a name and its text.
pub type Sample = (&'static str, &'static [(&'static str, &'static str)]);

pub(crate) const SAMPLES: &[Sample] = &[
    sample!("planner"),
    sample!("researcher", "skills/cite/SKILL.md"),
    sample!("writer"),
];

const PACK: [(&str, &str); 4] = [
    (chief::ID, "Chief"),
    ("researcher", "Researcher"),
    ("planner", "Planner"),
    ("writer", "Writer"),
];

pub(super) struct Picks {
    kept: Vec<&'static str>,
    coder: bool,
}

impl Picks {
    pub(super) fn chief(&self) -> bool {
        self.kept.contains(&chief::ID)
    }
}

impl Setup {
    pub(super) fn picks(&self, config: &Config, path: &Path) -> Option<Picks> {
        let dir = path.parent().unwrap_or(path);
        let data = config.data_dir()?;
        if !agents::list(Some(dir), &data).is_empty() {
            return None;
        }
        let menu: Vec<String> = (PACK.iter().zip(1..))
            .map(|((_, name), n)| format!("{n} {name}"))
            .collect();
        cooee_core::say!("  starter personas:  {}", menu.join("   "));
        let kept = self.ask("keep which? numbers, Enter keeps all four", "1 2 3 4");
        let kept = kept
            .split([' ', ','])
            .filter_map(|w| w.parse::<usize>().ok());
        let kept = kept.filter_map(|n| PACK.get(n.checked_sub(1)?).map(|p| p.0));
        let coder = self.ask("Add a coding persona? [y/N]", "n");
        Some(Picks {
            kept: kept.collect(),
            coder: coder.starts_with(['y', 'Y']),
        })
    }

    pub(super) fn pack(
        &self,
        config: &Config,
        path: &Path,
        picks: Option<&Picks>,
    ) -> Result<(), String> {
        let skipped = step("personas", picks.is_none());
        let Some(picks) = picks.filter(|_| !skipped) else {
            return Ok(());
        };
        let dir = path.parent().unwrap_or(path);
        let data = config.data_dir().ok_or("no data folder")?;
        let agent = self.agent(config, dir, &data);
        let samples = SAMPLES.iter().filter(|(id, _)| picks.kept.contains(id));
        for (id, files) in samples {
            let home = dir.join("agents").join(id);
            self.write(&home, "", || {
                for (name, text) in *files {
                    cooee_core::write_private(&home.join(name), text.as_bytes())
                        .map_err(|e| format!("{}: {e}", home.join(name).display()))?;
                }
                agents::switched(dir, &data, id, &agent)
                    .map(drop)
                    .map_err(|e| format!("{id}: {e}"))
            })?;
        }
        if !picks.coder {
            return Ok(());
        }
        self.write(&dir.join("agents/coder"), "", || {
            let coder = Agent {
                name: "Coder".to_owned(),
                agent,
                cards: Some("show".to_owned()),
                purpose: Some(Purpose {
                    role: "Coder".to_owned(),
                    use_for: "writing, fixing and explaining code".to_owned(),
                }),
                character:
                    "Writes and fixes code.\n\nCareful and direct. You read before you change.\n"
                        .to_owned(),
                instructions: "- Read the code you change first, and keep each change small.\n\
                               - Say what you changed and how you checked it.\n"
                    .to_owned(),
                ..Agent::default()
            };
            agents::save(dir, &data, coder)
                .map(drop)
                .map_err(|e| format!("coder: {e}"))
        })
    }

    fn agent(&self, config: &Config, dir: &Path, data: &Path) -> String {
        let installed = || {
            let shed = Shed::new(config.shed_dir.as_deref());
            shed.installed().ok()?.into_iter().next().map(|a| a.id)
        };
        let fallback = || provider::defaults().into_iter().next().map(|s| s.agent);
        chief::find(Some(dir), data)
            .map(|a| a.agent)
            .or_else(|| self.chief_agent.clone())
            .or_else(installed)
            .or_else(fallback)
            .unwrap_or_default()
    }
}
