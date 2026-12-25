use crate::mcp::{Server, Source};

use super::{Auth, Builtin, Endpoints, HttpsUrl, Net, Reply, Target, Transport, tokens::Secret};

#[derive(Clone, Copy)]
pub(super) enum Way {
    Mcp(Transport),
    Builtin(Builtin),
}

impl Way {
    pub(super) fn resource(self, url: &HttpsUrl) -> &str {
        match self {
            Self::Mcp(_) => url.as_str(),
            Self::Builtin(_) => "",
        }
    }
}

pub(super) fn target(s: &Server) -> Result<(HttpsUrl, Way, Auth), String> {
    match s.source()? {
        Source::Catalogue(e) => match &e.target {
            Target::Url { url, transport } => {
                Ok((url.clone(), Way::Mcp(*transport), e.auth.clone()))
            }
            Target::Builtin { builtin, url } => {
                Ok((url.clone(), Way::Builtin(*builtin), e.auth.clone()))
            }
        },
        Source::Typed {
            url,
            transport,
            auth,
            ..
        } => Ok((url, Way::Mcp(transport), auth)),
        Source::Command { .. } => Err(format!("{} runs on the Mac: it has no sign-in", s.name)),
    }
}

pub(super) fn redirect(origin: &str, host: &str) -> Result<String, String> {
    let name = cooee_base::host_of(host);
    let local = name.is_some_and(|h| cooee_base::LOOPBACK.contains(&h));
    let secure = name.is_some() && origin == format!("https://{host}");
    if secure || (local && origin == format!("http://{host}")) {
        Ok(format!("{origin}/connectors/callback"))
    } else {
        Err(
            "sign-in needs HTTPS: reach cooee through `tailscale serve`, at the Mac's tailnet name"
                .to_owned(),
        )
    }
}

fn first_ok(net: &dyn Net, urls: &[String]) -> Option<Reply> {
    urls.iter()
        .find_map(|u| net.fetch("GET", u, &[], None).ok().filter(Reply::ok))
}

pub(super) fn bearer(a: &Secret) -> (String, String) {
    ("Authorization".to_owned(), format!("Bearer {}", a.expose()))
}

pub(super) fn authorize_link(
    (authorize, way): (&HttpsUrl, Way),
    client: (&str, &str),
    pkce: (&str, &str),
    (scopes, resource): (&[String], &str),
) -> String {
    let open = super::authorize_url(authorize, client, pkce, scopes, resource);
    match way {
        Way::Builtin(b) => format!("{open}&{}", super::form(b.authorize_extra())),
        Way::Mcp(_) => open,
    }
}

pub(super) fn endpoints(net: &dyn Net, issuer: &HttpsUrl) -> Result<Endpoints, String> {
    let doc = first_ok(net, &super::issuer_metadata(issuer))
        .ok_or_else(|| format!("{} has no sign-in metadata", issuer.as_str()))?;
    Endpoints::read(issuer, &doc.json())
}

pub(super) fn discover(
    net: &dyn Net,
    (url, way): (&HttpsUrl, Way),
    pinned: Option<&HttpsUrl>,
) -> Result<(HttpsUrl, Endpoints), String> {
    let named = match way {
        Way::Mcp(_) => {
            first_ok(net, &super::resource_metadata(url)).map(|r| super::issuer_of(&r.json()))
        }
        Way::Builtin(_) => None,
    };
    let same = |a: &HttpsUrl, b: &HttpsUrl| {
        a.as_str().trim_end_matches('/') == b.as_str().trim_end_matches('/')
    };
    let issuer = match (named, pinned) {
        (Some(Ok(i)), Some(p)) if !same(&i, p) => {
            return Err(format!(
                "the server now names the sign-in server {}, not its reviewed {}: refused until its entry is reviewed again",
                i.as_str(),
                p.as_str()
            ));
        }
        (Some(Ok(i)), _) => i,
        (_, Some(p)) => p.clone(),
        (Some(Err(e)), None) => return Err(e),
        (None, None) => return Err("the server has no sign-in metadata".to_owned()),
    };
    let ends = endpoints(net, &issuer)?;
    Ok((issuer, ends))
}
