use cooee_proto::api::RoutineRow;

/// One routine or heartbeat row in the persona panel.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RoutineItem {
    pub id: String,
    pub name: String,
    pub when: String,
    pub on: bool,
    pub url: Option<String>,
    pub next: Option<String>,
}

impl From<RoutineRow> for RoutineItem {
    fn from(r: RoutineRow) -> Self {
        Self {
            id: r.id,
            name: r.name,
            when: r.when,
            on: r.on,
            url: r.url,
            next: r.next,
        }
    }
}
