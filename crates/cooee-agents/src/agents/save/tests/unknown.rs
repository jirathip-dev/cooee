use super::*;

#[test]
fn a_connector_taken_out_leaves_the_others_their_unknown_keys_and_limits() {
    let dir = scratch("unpick-unknown");
    save(&dir, &dir, named("Kai")).unwrap();
    let file = dir.join("agents/kai/agent.toml");
    let base = fs::read_to_string(&file).unwrap();
    let (typo, whole) = (
        "\n[[mcp]]\nserver = \"gl\"\ntool = [\"read\"]\n",
        "\n[[mcp]]\nserver = \"gh\"\n",
    );
    for rows in [format!("{typo}{whole}"), format!("{whole}{typo}")] {
        for (gone, left, writes) in [("gl", whole, true), ("gh", typo, false)] {
            fs::write(&file, format!("{base}{rows}")).unwrap();
            let kai = unpick(&dir, &dir, "kai", gone).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), format!("{base}{left}"));
            assert_eq!(kai.mcp.len(), 1);
            assert_eq!(kai.mcp[0].allows("write"), writes);
            assert_eq!(kai.unknown.is_empty(), writes);
        }
    }
}

#[test]
fn an_inline_heartbeat_switched_on_keeps_its_unknown_key() {
    let dir = scratch("inline");
    save(&dir, &dir, named("Kai")).unwrap();
    let file = dir.join("agents/kai/agent.toml");
    let base = fs::read_to_string(&file).unwrap();
    let beat = "heartbeat = { on = false, fuse = 3 }\n";
    fs::write(&file, format!("{beat}{base}")).unwrap();
    let mut kai = find(Some(&dir), &dir, "kai").unwrap();
    kai.heartbeat.as_mut().unwrap().on = true;
    let kai = save(&dir, &dir, kai).unwrap();
    assert_eq!(kai.unknown, ["heartbeat.fuse"]);
    let on = beat.replace("false", "true");
    assert_eq!(fs::read_to_string(&file).unwrap(), format!("{on}{base}"));
}

#[test]
fn a_connector_taken_out_of_a_mixed_list_leaves_the_other_its_unknown_key() {
    let dir = scratch("unpick-mixed");
    save(&dir, &dir, named("Kai")).unwrap();
    let file = dir.join("agents/kai/agent.toml");
    let base = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        format!("mcp = [{{ server = 'gh', tool = ['read'] }}, ['abc']]\n{base}"),
    )
    .unwrap();
    let kai = unpick(&dir, &dir, "kai", "abc").unwrap();
    assert_eq!(kai.unknown, ["mcp[0].tool"]);
    assert!(kai.warning().is_some() && kai.connectors().next().is_none());
    let left = format!("mcp = [{{ server = 'gh', tool = ['read'] }}]\n{base}");
    assert_eq!(fs::read_to_string(&file).unwrap(), left);
}

#[test]
fn a_connector_with_a_repeated_value_too_many_stays_off_when_its_tools_change() {
    let dir = scratch("pick-repeated");
    save(&dir, &dir, named("Kai")).unwrap();
    let file = dir.join("agents/kai/agent.toml");
    let base = fs::read_to_string(&file).unwrap();
    let text = format!("mcp = [['gh', [], 'main', 'gh']]\n{base}");
    fs::write(&file, &text).unwrap();
    let mut kai = find(Some(&dir), &dir, "kai").unwrap();
    assert_eq!(kai.unknown, ["mcp[0][3]"]);
    kai.mcp[0].tools = Some(vec!["read".to_owned()]);
    assert!(pick(&dir, &dir, "kai", kai.mcp).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    let kai = find(Some(&dir), &dir, "kai").unwrap();
    assert!(kai.connectors().next().is_none());
}
