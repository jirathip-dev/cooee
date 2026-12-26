use std::path::Path;

use crate::{
    Place,
    tail::{REASON, one_line},
    tool::said,
};

const HOME: &str =
    "http://192.168.1.1/ http://100.100.100.100/ http://127.0.0.1:7780/ http://169.254.169.254/";

/// One thing that was tried from inside the computer.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    pub what: &'static str,
    pub good: bool,
    pub said: String,
}

/// Tries, from inside the computer: the public web, the home network through the filter, and any network without it.
#[must_use]
pub fn check(place: &Place) -> Vec<Finding> {
    let code = "curl -s --noproxy '' -m 20 -o /dev/null -w '%{http_code} '";
    let tries = [
        (
            "it reaches the public web",
            format!("{code} https://example.com/"),
            "200",
        ),
        (
            "the filter refuses the home network",
            format!("for u in {HOME}; do {code} $u; done"),
            "403 403 403 403",
        ),
        (
            "it has no network of its own",
            "curl -s -m 20 -o /dev/null -w '%{http_code} ' --noproxy '*' https://1.1.1.1/; ls /sys/class/net".to_owned(),
            "000 lo",
        ),
    ];
    tries
        .map(|(what, script, wanted)| try_one(place, what, &script, wanted))
        .into()
}

/// Whether the shed inside the computer answers, so that the Mac's can link to it.
#[must_use]
pub fn ready(place: &Place) -> bool {
    inside(place, "shed ls").is_ok()
}

fn inside(place: &Place, script: &str) -> Result<String, String> {
    let config = place.ssh_config();
    let config = config.to_string_lossy();
    let args = ["-F", &config, "-o", "BatchMode=yes", place.name(), script];
    said(Path::new("/usr/bin/ssh"), &args, b"", REASON)
}

fn try_one(place: &Place, what: &'static str, script: &str, wanted: &str) -> Finding {
    let said = inside(place, &format!("{script}; true"));
    let said = one_line(&said.unwrap_or_else(|e| e));
    Finding {
        what,
        good: said == wanted,
        said,
    }
}
