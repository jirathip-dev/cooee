use cooee_core::{Config, agents, skills};

use crate::cli::{Failed, Flag, Invocation};

pub(super) const USAGE: &str = "skill add <persona> <name> | skill list";
pub(super) const FLAGS: &[Flag] = &[];

pub(super) fn run(inv: &Invocation) -> Result<(), Failed> {
    Ok(skill(&inv.config()?, &inv.rest(), inv.usage())?)
}

fn skill(config: &Config, args: &[&str], usage: &str) -> Result<(), String> {
    let lib = skills::library(config.skill_index.as_deref()).map_err(|e| e.to_string())?;
    match args {
        ["add", persona, name] => {
            let dir = config.dir.as_deref().ok_or("no config folder")?;
            let data = config
                .data_dir()
                .ok_or("no data folder: set `data` or HOME")?;
            let home = agents::home(dir, persona).map_err(|e| e.to_string())?;
            let name: skills::Name = name.parse().map_err(|e: skills::Error| e.to_string())?;
            let work = data.join("skills-fetch");
            let s = lib
                .add(&skills::folder(&home), &name, &skills::fetch(&work))
                .map_err(|e| e.to_string())?;
            cooee_core::say!("added {} to {persona}: {}", s.name(), s.description());
        }
        ["list"] => {
            let starter = skills::starter();
            for src in lib.sources() {
                for n in &src.skills {
                    let about = starter.iter().find(|s| s.name() == n);
                    let about = about.map_or(src.url.as_str(), skills::Skill::description);
                    cooee_core::say!("{n}  {about}");
                }
            }
        }
        _ => return Err(usage.to_owned()),
    }
    Ok(())
}
