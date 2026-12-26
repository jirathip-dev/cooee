use std::path::Path;

use cooee_core::{
    agents::{self, Agent},
    mcp::Server,
    provider::{Channel, Gap, Setup, Want},
    rules::Rules,
    skills,
};

use super::{HubError, Recipe};
use cooee_core::logins::Logins;

pub fn persona(
    logins: &Logins,
    a: &Agent,
    account: Option<&str>,
    (data, config, registry): (&Path, Option<&Path>, &[Server]),
) -> Result<Recipe, HubError> {
    let skills = skills::known(a, config).mark;
    let brief = agents::brief(a, config);
    let off = agents::off(a, registry);
    let run = data.join("run").join(&a.id);
    let home = config.and_then(|c| agents::home(c, &a.id).ok());
    let rules = home.map_or_else(Rules::default, |h| {
        Rules::load(&h, a.work_folder().as_deref())
    });
    let want = Want {
        brief: &brief,
        off: &off,
        asks: rules.asks(a.policy.as_deref()),
        run: &run,
    };
    let setup = logins.session(&a.agent, &want);
    let signed = setup.is_some();
    let setup = setup.unwrap_or_else(|| Setup::plain(&want));
    let (account, mut launch) = logins.agent(a, (account, setup.meta), data)?;
    for (file, text) in &setup.files {
        let file = run.join(file);
        cooee_core::write_private(&file, text.as_bytes())
            .map_err(|e| HubError::Refused(format!("{}: {e}", file.display())))?;
    }
    launch.policy = Some("ask".to_owned());
    launch.env.extend(setup.env);
    launch.args.extend(setup.args);
    let default_login = signed && launch.account.is_none();
    let home = default_login
        .then(|| logins.own_home(&a.agent, &run))
        .flatten();
    let own = default_login && home.is_none();
    launch.env.extend(home);
    let gaps = setup.gaps.into_iter();
    Ok(Recipe {
        account,
        profile: a.id.clone(),
        launch,
        skills,
        instructions: if setup.brief == Channel::System {
            String::new()
        } else {
            brief
        },
        gaps: gaps.filter(|g| own || *g != Gap::PersonalFiles).collect(),
        ..Recipe::default()
    })
}
