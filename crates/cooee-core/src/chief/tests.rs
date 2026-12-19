use std::fs;

use super::*;

#[test]
fn a_create_that_stopped_partway_is_finished_on_retry() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-chief-retry-{}", std::process::id())),
    );
    let (config, data) = (dir.join("config"), dir.join("data"));
    let d = config.join("agents").join(ID);
    fs::create_dir_all(&d).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(d.join("CHARACTER.md"), "half").unwrap();
    let chief = create(&config, &data, "fake-acp").unwrap();
    assert_eq!(chief.role, Role::Chief);
    assert_eq!(chief.character, CHARACTER);
    assert_eq!(chief.instructions, INSTRUCTIONS);
    assert_eq!(
        create(&config, &data, "fake-acp").unwrap().character,
        CHARACTER
    );
}
