use super::*;
use pbsgui_ipc::protocol::{JobSource, SqlConnection};
use std::collections::{BTreeMap, BTreeSet};

// Bump when a release can no longer read the previous controller configuration.
// The release workflow publishes this alongside the relay protocol number.
const CONFIG_SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Contract {
    config: u32,
    relay: u32,
}

impl Contract {
    pub(super) fn for_tag(releases: &Value, tag: &str) -> Option<Self> {
        let release = releases
            .as_array()?
            .iter()
            .find(|entry| entry["tag_name"] == tag)?;
        Self::from_release(release["body"].as_str()?)
    }

    pub(super) fn from_release(body: &str) -> Option<Self> {
        let values = body.lines().find_map(|line| {
            line.trim()
                .strip_prefix("<!-- pbsgui-compatibility: config=")?
                .strip_suffix(" -->")?
                .split_once(" relay=")
        })?;
        Some(Self {
            config: values.0.parse().ok()?,
            relay: values.1.parse().ok()?,
        })
    }

    pub(super) fn reads_configuration(self) -> bool {
        self.config == CONFIG_SCHEMA
    }
}

fn affected_relays<'a>(
    connection: &'a SqlConnection,
    relays: &BTreeMap<String, &str>,
) -> Vec<&'a str> {
    connection
        .relay_agent
        .iter()
        .chain(
            connection
                .replicas
                .iter()
                .filter_map(|replica| replica.relay_agent.as_ref()),
        )
        .map(String::as_str)
        .filter(|name| relays.contains_key(*name))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(super) fn review(
    source: &str,
    release: &Release,
    contract: Option<Contract>,
) -> anyhow::Result<Option<Value>> {
    let known = contract.is_some_and(Contract::reads_configuration);
    let registered = crate::relay::management::file()?.agents;
    let live = crate::relay::server::global()
        .map(|server| server.agents())
        .unwrap_or_default();
    let connections = crate::connstore::sql_connections();
    let jobs = crate::jobstore::JobStore::load();
    ensure!(connections.load_error().is_none() && jobs.load_error().is_none(), "Saved SQL connections or jobs could not be read. Resolve the configuration error before switching releases.");
    let connections = connections.list();
    let jobs = jobs.list();
    let mut names: BTreeSet<_> = registered.into_iter().collect();
    for connection in &connections {
        names.extend(connection.relay_agent.iter().cloned());
        names.extend(
            connection
                .replicas
                .iter()
                .filter_map(|replica| replica.relay_agent.clone()),
        );
    }
    let affected: BTreeMap<_, _> = names
        .into_iter()
        .filter_map(|name| {
            let reason = match (contract, live.iter().find(|agent| agent.name == name)) {
                _ if !known => "Release configuration support could not be verified",
                (Some(target), Some(agent)) if target.relay != agent.protocol => {
                    "Relay protocol requires an update"
                }
                (Some(target), None)
                    if target.relay != crate::relay::proto::RELAY_PROTO_VERSION =>
                {
                    "Offline enrollment needs verification after the protocol change"
                }
                _ => return None,
            };
            Some((name, reason))
        })
        .collect();
    let linked: BTreeMap<_, _> = connections
        .iter()
        .filter_map(|connection| {
            let relays = affected_relays(connection, &affected);
            (!known || !relays.is_empty()).then_some((
                &connection.id,
                json!({"name":connection.name,"relays":relays}),
            ))
        })
        .collect();
    let mut affected_jobs: Vec<_> = jobs
        .iter()
        .filter_map(|job| {
            let connection = match &job.source {
                JobSource::Sql { connection_id, .. } => linked.get(connection_id),
                _ => None,
            };
            (!known || connection.is_some()).then_some(
                json!({"id":job.id,"name":job.name,"connection":connection.map(|c| &c["name"])}),
            )
        })
        .collect();
    affected_jobs.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    if known && affected.is_empty() {
        return Ok(None);
    }
    let mut view = json!({"repository":source,"release":release.tag,"configuration_verified":known,
        "relays":affected.into_iter().map(|(name,reason)| json!({"name":name,"reason":reason})).collect::<Vec<_>>(),
        "connections":linked.into_values().collect::<Vec<_>>(),"jobs":affected_jobs});
    let identity = serde_json::to_vec(&(&view, release, contract))?;
    view["token"] = json!(format!("{:x}", Sha256::digest(identity)));
    Ok(Some(view))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contracts_require_an_explicit_schema_and_relay_protocol() {
        assert!(Contract::from_release("Compatibility improvements").is_none());
        assert!(Contract::from_release("<!-- pbsgui-compatibility: config=1 -->").is_none());
        let known = format!("<!-- pbsgui-compatibility: config={CONFIG_SCHEMA} relay=2 -->");
        assert!(Contract::from_release(&known)
            .unwrap()
            .reads_configuration());
        let unknown = format!(
            "<!-- pbsgui-compatibility: config={} relay=2 -->",
            CONFIG_SCHEMA + 1
        );
        assert!(!Contract::from_release(&unknown)
            .unwrap()
            .reads_configuration());
    }

    #[test]
    fn a_relay_dependency_includes_replica_paths_without_flagging_direct_connections() {
        let direct =
            json!({"id":"sql","name":"SQL","server":"example","auth":{"kind":"integrated"}});
        let affected = BTreeMap::from([("replica-relay".to_owned(), "Update required")]);
        let connection = serde_json::from_value(direct.clone()).unwrap();
        assert!(affected_relays(&connection, &affected).is_empty());
        let mut with_replica = direct;
        with_replica["replicas"] = json!([{"server":"replica","relay_agent":"replica-relay"}]);
        let connection = serde_json::from_value(with_replica).unwrap();
        assert_eq!(affected_relays(&connection, &affected), ["replica-relay"]);
    }
}
