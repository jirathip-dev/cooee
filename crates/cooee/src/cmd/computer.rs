use cooee_core::computer::{self, Container, Place, State};

use crate::cli::{Failed, Flag, Invocation};

pub(super) const USAGE: &str = "computer up|status|check|down";
pub(super) const FLAGS: &[Flag] = &[];

pub(super) fn run(inv: &Invocation) -> Result<(), Failed> {
    let rest = inv.rest();
    let &[word] = rest.as_slice() else {
        return Err(Failed::Usage);
    };
    let data = inv.config()?.data_dir();
    let data = data.ok_or_else(|| "no data folder: set `data` or HOME".to_owned())?;
    let place = Place::new(&data, inv.instance());
    match word {
        "up" => up(&place)?,
        "status" => status(&place)?,
        "check" => check(&place)?,
        "down" => computer::down(&Container, &place)?,
        _ => return Err(Failed::Usage),
    }
    Ok(())
}

fn up(place: &Place) -> Result<(), String> {
    computer::up(&Container, place, &mut |step| cooee_core::say!("{step}"))?;
    cooee_core::say!("the bots' computer is on; it reaches the web while `cooee serve` runs");
    Ok(())
}

fn status(place: &Place) -> Result<(), String> {
    let is = match computer::state(&Container, place)? {
        State::NoTool => "not available: Apple's container tool is not installed",
        State::NotMade => "not made yet: `cooee computer up` makes it",
        State::Stopped => "stopped",
        State::Old { .. } => {
            "from an older cooee: `cooee computer up` replaces it and keeps its files"
        }
        State::Running => "running",
    };
    cooee_core::say!("{is}");
    Ok(())
}

fn check(place: &Place) -> Result<(), String> {
    let found = computer::check(place);
    for f in &found {
        let mark = if f.good { "ok  " } else { "FAIL" };
        cooee_core::say!("{mark}  {}  ({})", f.what, f.said);
    }
    if found.iter().all(|f| f.good) {
        Ok(())
    } else {
        Err("the bots' computer did not pass".to_owned())
    }
}
