use cooee_core::{Config, secrets};

/// `cooee secrets`: [`secrets::migrate`], then reads each saved secret back; names only, never a value.
pub fn check(config: &Config) -> Result<(), String> {
    let data = config
        .data_dir()
        .ok_or("no data folder: set `data` or HOME")?;
    for name in secrets::migrate(&data).map_err(|e| format!("secrets: {e}"))? {
        cooee_core::say!("moved {name} into the keychain");
    }
    let mut failed = 0;
    for name in secrets::names(&data).map_err(|e| format!("secrets: {e}"))? {
        let why = match secrets::get(&data, &name) {
            Ok(Some(_)) => {
                cooee_core::say!("ok   {name}");
                continue;
            }
            Ok(None) => "gone".to_owned(),
            Err(e) => e.to_string(),
        };
        cooee_core::say!("FAIL {name}: {why}");
        failed += 1;
    }
    if failed == 0 {
        Ok(())
    } else {
        Err(format!("{failed} secret(s) can't be read"))
    }
}
