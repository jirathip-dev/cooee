use std::{
    cell::Cell,
    os::unix::fs::{PermissionsExt, symlink},
    sync::Barrier,
    thread,
};

use super::*;
use crate::{
    agents::{home, make},
    memory::{self, By, Edit},
    rules::{Asks, Rules},
    skills::{self, Skill},
};

const KAI: &str = "name = \"Kai\"\nagent = \"one\"\n";

fn made(name: &str, id: &str, toml: &str) -> (PathBuf, Home) {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-remove-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    drop(
        make(
            &dir,
            id,
            &[("agent.toml", toml), ("INSTRUCTIONS.md", "mine")],
        )
        .unwrap(),
    );
    let h = home(&dir, id).unwrap();
    (dir, h)
}

fn whole(h: &Home, toml: &str) {
    let read = |f: &str| fs::read_to_string(h.path().join(f)).unwrap();
    assert_eq!(
        (
            read("agent.toml").as_str(),
            read("INSTRUCTIONS.md").as_str()
        ),
        (toml, "mine")
    );
}

fn refused_before_first(h: &Home) -> io::Error {
    let ran = Cell::new(false);
    let first = || {
        ran.set(true);
        Ok(())
    };
    let why = remove(h, first).unwrap_err();
    assert!(!ran.get());
    why
}

#[test]
fn chief_is_never_deleted_when_its_file_cannot_be_understood() {
    for (n, toml) in ["role = \"chief\"\nname = ", "role = \"chief\"\n"]
        .iter()
        .enumerate()
    {
        let (_dir, h) = made(&format!("chief-{n}"), CHIEF, toml);
        let why = refused_before_first(&h).to_string();
        assert!(why.contains("Chief can't be deleted"), "{why}");
        whole(&h, toml);
    }
    let (_dir, h) = made("chief-other", "kai", "name = ");
    remove(&h, || Ok(())).unwrap();
    assert!(!h.path().exists());
}

#[test]
fn a_folder_that_cannot_be_emptied_or_moved_stays_with_what_goes_with_it() {
    let (dir, h) = made("unwritable", "kai", KAI);
    let skills = h.path().join("skills/cite");
    fs::create_dir_all(&skills).unwrap();
    fs::write(skills.join("SKILL.md"), "cite").unwrap();
    for locked in [h.path(), &skills, &dir.join("agents")] {
        let mode = |m| fs::set_permissions(locked, fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        let why = refused_before_first(&h);
        mode(0o755);
        assert_eq!(why.kind(), io::ErrorKind::PermissionDenied, "{why}");
        whole(&h, KAI);
        assert!(skills.join("SKILL.md").exists());
    }
    remove(&h, || Ok(())).unwrap();
    assert!(!h.path().exists());
}

#[test]
fn a_bot_is_put_back_when_what_goes_with_it_could_not_be_dropped() {
    let (dir, h) = made("back", "kai", KAI);
    let first = || {
        assert!(!h.path().exists());
        Err(io::Error::other("no routines"))
    };
    assert_eq!(remove(&h, first).unwrap_err().to_string(), "no routines");
    whole(&h, KAI);
    drop(h.hold().unwrap());
    remove(&h, || Ok(())).unwrap();
    assert_eq!(names(&dir), ["kai.lock"]);
}

fn names(dir: &Path) -> Vec<String> {
    let all = fs::read_dir(dir.join("agents")).unwrap().flatten();
    let mut all: Vec<String> = all.map(|f| f.file_name().into_string().unwrap()).collect();
    all.sort();
    all
}

#[test]
fn a_delete_follows_no_link_and_keeps_what_an_earlier_one_left() {
    let (dir, h) = made("link", "kai", KAI);
    let (outside, agents) = (dir.join("outside"), dir.join("agents"));
    let left = [outside.join("kai"), agents.join(".deleted-1/kai")];
    for left in &left {
        fs::create_dir_all(left).unwrap();
        fs::write(left.join("keep.md"), "keep").unwrap();
    }
    symlink(&outside, agents.join(".deleted")).unwrap();
    remove(&h, || Err(io::Error::other("no routines"))).unwrap_err();
    whole(&h, KAI);
    remove(&h, || Ok(())).unwrap();
    for left in &left {
        assert_eq!(fs::read_to_string(left.join("keep.md")).unwrap(), "keep");
    }
    assert_eq!(names(&dir), [".deleted", ".deleted-1", "kai.lock"]);

    let (dir, h) = made("linked-bot", "kai", KAI);
    let real = dir.join("real");
    fs::rename(h.path(), &real).unwrap();
    symlink(&real, h.path()).unwrap();
    remove(&h, || Ok(())).unwrap();
    assert_eq!(names(&dir), ["kai.lock"]);
    assert_eq!(fs::read_to_string(real.join("agent.toml")).unwrap(), KAI);
}

type Writer<'a> = Box<dyn FnOnce() -> io::Result<()> + Send + 'a>;

fn writers(h: &Home) -> Vec<Writer<'_>> {
    let note = Edit {
        text: Some("Likes tea".to_owned()),
        ..Edit::default()
    };
    let skill = Skill::new("trips".parse().unwrap(), "For trips.", "Pack.").unwrap();
    vec![
        Box::new(move || memory::remember(h, By::Owner, &note, 1).map(drop)),
        Box::new(|| memory::append_log(h, 1, "Worked.")),
        Box::new(|| memory::prune(h, 1, 1)),
        Box::new(move || skills::change(h, |to| to.save(&skill, None)).map_err(skills::io_err)),
        Box::new(|| Rules::set_asks(h, None, Asks::All)),
    ]
}

fn removed_amid_writes(
    (dir, h): (&Path, &Home),
    end: io::Result<()>,
) -> (io::Result<()>, Vec<io::Result<()>>) {
    drop(make(dir, "zoe", &[("agent.toml", KAI)]).unwrap());
    let zoe = home(dir, "zoe").unwrap();
    let all = writers(h);
    let start = &Barrier::new(all.len() + 1);
    thread::scope(|s| {
        let mut wrote = Vec::new();
        let removed = remove(h, || {
            wrote.extend(all.into_iter().map(|w| {
                s.spawn(move || {
                    start.wait();
                    w()
                })
            }));
            start.wait();
            for _ in 0..10 {
                for w in writers(&zoe) {
                    w().unwrap();
                }
                skills::change(&zoe, |to| to.remove(&"trips".parse().unwrap())).unwrap();
                assert!(!h.path().exists(), "a write made the folder again");
            }
            assert!(wrote.iter().all(|w| !w.is_finished()));
            end
        });
        remove(&zoe, || Ok(())).unwrap();
        let wrote = wrote.into_iter().map(|w| w.join().unwrap());
        (removed, wrote.collect())
    })
}

#[test]
fn a_write_during_a_delete_that_fails_waits_and_lands_in_the_bot_put_back() {
    let (dir, h) = made("amid-failed", "kai", KAI);
    fs::write(h.path().join("memory.md"), "- no id yet\n").unwrap();
    let (removed, wrote) = removed_amid_writes((&dir, &h), Err(io::Error::other("no routines")));
    assert_eq!(removed.unwrap_err().to_string(), "no routines");
    assert!(wrote.iter().all(Result::is_ok), "{wrote:?}");
    whole(&h, KAI);
    let notes: Vec<String> = memory::notes(&h).into_iter().map(|n| n.text).collect();
    assert_eq!(notes, ["no id yet", "Likes tea"]);
    assert!(memory::log(&h, "1970-01-01").unwrap().contains("Worked."));
    assert!(h.path().join("skills/trips/SKILL.md").exists());
    assert!(h.path().join("rules.toml").exists());
    assert_eq!(names(&dir), ["kai", "kai.lock", "zoe.lock"]);
}

#[test]
fn a_write_during_a_delete_never_brings_the_bot_back() {
    let (dir, h) = made("amid-done", "kai", KAI);
    let (removed, wrote) = removed_amid_writes((&dir, &h), Ok(()));
    removed.unwrap();
    for w in wrote {
        assert_eq!(w.unwrap_err().kind(), io::ErrorKind::NotFound);
    }
    assert_eq!(names(&dir), ["kai.lock", "zoe.lock"]);
}

#[test]
fn notes_are_read_without_waiting_while_the_bot_is_held() {
    let (_dir, h) = made("notes-held", "kai", KAI);
    let file = h.path().join("memory.md");
    fs::write(&file, "- no id yet\n").unwrap();
    let held = h.hold().unwrap();
    let read = memory::notes(&h);
    assert_eq!(fs::read_to_string(&file).unwrap(), "- no id yet\n");
    drop(held);
    assert_eq!(memory::notes(&h), read);
    assert!(fs::read_to_string(&file).unwrap().contains(&read[0].id));
}
