use cooee_core::Config;

use crate::cli::{Failed, Flag, Invocation};

pub(super) const USAGE: &str = "serve";
pub(super) const FLAGS: &[Flag] = &[];

pub(super) fn run(inv: &Invocation) -> Result<(), Failed> {
    match inv.rest().as_slice() {
        [] => Ok(serve(&inv.config()?)?),
        _ => Err(Failed::Usage),
    }
}

fn serve(config: &Config) -> Result<(), String> {
    if let Err(e) = crate::cli::migrate(config, false) {
        cooee_core::note!("cooee: {e}");
    }
    if let Some(data) = config.data_dir() {
        std::thread::spawn(move || match cooee_core::secrets::migrate(&data) {
            Ok(moved) if moved.is_empty() => {}
            Ok(moved) => {
                cooee_core::note!("cooee: moved into the keychain: {}", moved.join(", "));
            }
            Err(e) => cooee_core::note!("cooee: secrets: {e}"),
        });
    }
    let mut advert = None;
    let served = cooee_server::serve(config, |addr| {
        cooee_core::say!("cooee: listening on http://{addr}");
        advert = crate::service::Advert::start(config);
    });
    drop(advert);
    served.map_err(|e| e.to_string())
}
