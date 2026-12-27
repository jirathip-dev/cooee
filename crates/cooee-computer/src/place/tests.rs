use std::process::Command;

use super::IMAGE;

fn passes(tests: &str) {
    let here = env!("CARGO_MANIFEST_DIR");
    let ran = Command::new("python3")
        .args(["-I", "-B", &format!("{here}/src/place/{tests}")])
        .arg(format!("{here}/image"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}");
}

#[test]
fn the_browser_tools_pass_their_own_tests() {
    passes("browser_test.py");
}

#[test]
fn a_page_is_told_whole_by_a_real_browser() {
    passes("outline_test.py");
}

#[test]
fn the_browser_tools_do_what_is_meant_in_a_real_browser() {
    passes("tools_test.py");
}

#[test]
fn the_owners_hands_reach_only_the_bots_own_window() {
    passes("screen_test.py");
}

#[test]
fn every_file_the_image_copies_is_sent_with_it() {
    let (_, recipe) = IMAGE[0];
    let copies = recipe.lines().filter_map(|l| l.strip_prefix("COPY "));
    for line in copies {
        let words: Vec<&str> = line.split(' ').filter(|w| !w.starts_with("--")).collect();
        let (_, files) = words.split_last().unwrap();
        for file in files {
            assert!(IMAGE.iter().any(|(name, _)| name == file), "{file}");
            let roots = ["sshd_config", "start"].contains(file);
            assert!(
                roots || line.contains("--chmod=755 "),
                "the bot can't read {file}"
            );
        }
    }
}
