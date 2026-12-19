use crate::{
    cli::{Failed, Flag, Invocation},
    doctor::doctor,
};

pub(super) const USAGE: &str = "doctor [--fix]";
pub(super) const FLAGS: &[Flag] = &[Flag::Switch("--fix")];

pub(super) fn run(inv: &Invocation) -> Result<(), Failed> {
    match inv.rest().as_slice() {
        [] => Ok(doctor(&inv.config()?, inv.on("--fix"))?),
        _ => Err(Failed::Usage),
    }
}
