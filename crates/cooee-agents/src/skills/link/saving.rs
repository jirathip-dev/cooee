use std::{fs, io, path::Path, sync::Mutex};

use shed_skills::Git;

use super::*;

const FIRST: &str = "1111111111111111111111111111111111111111";
const LATER: &str = "2222222222222222222222222222222222222222";

struct Repo(Mutex<&'static str>);

impl Git for Repo {
    fn git(&self, _: &Path, args: &[&str]) -> io::Result<String> {
        let mut head = self.0.lock().unwrap();
        Ok(match args {
            ["fetch", .., want] => {
                *head = if *want == FIRST { FIRST } else { LATER };
                String::new()
            }
            ["rev-parse", ..] => format!("{head}\n"),
            ["ls-tree", ..] => "trips/SKILL.md\0".to_owned(),
            ["show", ..] => format!("---\nname: trips\ndescription: For trips.\n---\nAt {head}.\n"),
            _ => String::new(),
        })
    }
}

#[test]
fn a_linked_skill_is_shown_before_it_is_saved_and_saved_as_it_was_shown() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-link-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    let folder = Folder::at(dir.join("skills"), Limit::Short);
    let (git, work) = (Repo(Mutex::new("")), dir.join("work"));
    let fetch = Fetch {
        git: &git,
        work: &work,
    };
    let link: Link =
        "https://github.com/acme/kit/tree/1111111111111111111111111111111111111111/trips"
            .parse()
            .unwrap();
    let shown = link.fetch(&fetch, None, folder.limit()).unwrap();
    assert_eq!(shown.skill.body(), format!("At {FIRST}."));
    assert_eq!(folder.list().unwrap().skills, []);
    let main: Link = "https://github.com/acme/kit/tree/main/trips"
        .parse()
        .unwrap();
    let pin = shown.commit.parse().unwrap();
    let kept = main.fetch(&fetch, Some(&pin), folder.limit()).unwrap();
    kept.save(&folder).unwrap();
    let saved = folder.read(shown.skill.name()).unwrap();
    assert_eq!(saved, shown.skill);
    fs::remove_dir_all(&dir).ok();
}
