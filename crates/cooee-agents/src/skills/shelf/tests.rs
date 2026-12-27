use super::*;
use crate::agents;

const OLD: &str = "1111111111111111111111111111111111111111";
const NEW: &str = "2222222222222222222222222222222222222222";

struct Repo<'a> {
    bot: &'a Home,
    head: Mutex<String>,
}

impl Git for Repo<'_> {
    fn git(&self, _: &Path, args: &[&str]) -> io::Result<String> {
        drop(self.bot.try_hold()?);
        let mut head = self.head.lock().unwrap();
        Ok(match args {
            ["fetch", .., want] => {
                (*want).clone_into(&mut head);
                String::new()
            }
            ["rev-parse", ..] => format!("{head}\n"),
            ["show", at] => {
                let name = at.split('/').nth(1).unwrap();
                format!("---\nname: {name}\ndescription: For {name}.\n---\nAt {head}.\n")
            }
            _ => String::new(),
        })
    }
}

fn bot(name: &str) -> (PathBuf, Home) {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-shelf-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    drop(agents::make(&dir, "kai", &[("agent.toml", "")]).unwrap());
    let home = agents::home(&dir, "kai").unwrap();
    (dir, home)
}

fn library(commit: &str) -> super::super::Library {
    let index = format!(
        "[[source]]\nurl = \"https://x.example/kit\"\ncommit = \"{commit}\"\nskills = [\"bills\", \"trips\", \"notes\"]\n"
    );
    super::super::Library::parse(&index, &[]).unwrap()
}

#[test]
fn a_library_skill_is_fetched_with_the_bot_free_and_saved_with_it_held() {
    let (dir, home) = bot("stock");
    let repo = Repo {
        bot: &home,
        head: Mutex::default(),
    };
    let work = dir.join("skills-fetch");
    let fetch = Fetch {
        git: &repo,
        work: &work,
    };
    for name in ["bills", "trips", "notes"] {
        let name: Name = name.parse().unwrap();
        let old = library(OLD);
        let added = stock(&home, &fetch, |to, f| old.add(to, &name, f)).unwrap();
        assert_eq!(added.body(), format!("At {OLD}."));
        assert_eq!(folder(&home).read(&name).unwrap(), added);
    }
    let file = |name: &str| home.path().join(format!("skills/{name}/SKILL.md"));
    fs::write(file("notes"), "not a skill").unwrap();
    let mine = Skill::new("trips".parse().unwrap(), "For trips.", "Mine.").unwrap();
    change(&home, |to| to.save(&mine, Some(mine.name()))).unwrap();
    let new = library(NEW);
    let done = stock(&home, &fetch, |to, f| new.update(to, f)).unwrap();
    let kept = |n: &str| {
        done.iter()
            .any(|(name, u)| name.as_ref() == n && matches!(u, super::super::Update::Kept { .. }))
    };
    assert!(!kept("bills") && kept("trips") && kept("notes"), "{done:?}");
    let bills = fs::read_to_string(file("bills")).unwrap();
    assert!(bills.contains(NEW), "{bills}");
    assert_eq!(fs::read_to_string(file("trips")).unwrap(), mine.file());
    let mut left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
    left.retain(|f| f.file_name() != "agents");
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_skill_the_copy_did_not_have_is_never_fetched_while_the_bot_is_held() {
    let (dir, home) = bot("moved");
    let repo = Repo {
        bot: &home,
        head: Mutex::default(),
    };
    let work = dir.join("skills-fetch");
    let fetch = Fetch {
        git: &repo,
        work: &work,
    };
    let name = |n: &str| n.parse::<Name>().unwrap();
    let lib = library(OLD);
    let real = home.path().join("skills");
    let why = stock(&home, &fetch, |to, f| {
        let n = if to.path() == real { "trips" } else { "bills" };
        lib.add(to, &name(n), f)
    });
    let why = why.unwrap_err().to_string();
    assert!(why.contains(MOVED), "{why}");
    assert!(!real.exists());
}
