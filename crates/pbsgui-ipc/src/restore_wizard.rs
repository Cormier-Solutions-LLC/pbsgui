use crate::{SqlRestorePoint, SqlTemporaryCredentials};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SqlRestoreContext {
    pub job_id: String,
    pub database: String,
    pub point: SqlRestorePoint,
    #[serde(default)]
    pub target_connection_id: Option<String>,
    #[serde(default)]
    pub use_saved_credentials: bool,
    #[serde(default)]
    pub credentials: Option<SqlTemporaryCredentials>,
}
impl std::fmt::Debug for SqlRestoreContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqlRestoreContext")
            .field("job_id", &self.job_id)
            .field("database", &self.database)
            .field("point", &self.point)
            .field("target_connection_id", &self.target_connection_id)
            .field("use_saved_credentials", &self.use_saved_credentials)
            .field(
                "credentials",
                &self.credentials.as_ref().map(|_| "[redacted]"),
            )
            .finish()
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RestoreRecovery {
    Full,
    Simple,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RestoreFailure {
    Revert,
    Offline,
    Ignore,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RestorePlacement {
    Existing,
    ServerDefault,
    Directories { data: String, log: String },
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RestoreProcedureArgument {
    pub name: String,
    pub value: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RestorePostAction {
    None,
    Sql {
        script: String,
    },
    Procedure {
        database: String,
        schema: String,
        name: String,
        arguments: Vec<RestoreProcedureArgument>,
    },
}
impl std::fmt::Debug for RestorePostAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::Sql { .. } => f.write_str("Sql { script: [redacted] }"),
            Self::Procedure {
                database,
                schema,
                name,
                ..
            } => f
                .debug_struct("Procedure")
                .field("database", database)
                .field("schema", schema)
                .field("name", name)
                .field("arguments", &"[redacted]")
                .finish(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SqlRestorePlan {
    pub target_database: String,
    pub overwrite: bool,
    pub recovery: RestoreRecovery,
    pub placement: RestorePlacement,
    #[serde(default)]
    pub safety_directory: Option<String>,
    pub post_action: RestorePostAction,
    pub failure: RestoreFailure,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SqlRestoreWizardAction {
    Inspect,
    Browse {
        path: String,
    },
    Procedures {
        database: String,
        target_database: String,
    },
    Preview {
        plan: SqlRestorePlan,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TaskQuery {
    #[serde(default)]
    pub search: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub outcome: Option<String>,
    #[serde(default)]
    pub from: Option<i64>,
    #[serde(default)]
    pub to: Option<i64>,
    #[serde(default)]
    pub page: usize,
    #[serde(default)]
    pub page_size: usize,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_debug_never_prints_temporary_passwords_or_script_arguments() {
        let context:SqlRestoreContext=serde_json::from_value(serde_json::json!({"job_id":"fixture","database":"Orders","point":{"kind":"full","backup_time":1},"credentials":{"auth":{"kind":"sql_login","username":"fixture"},"password":"private-fixture-password"}})).unwrap();
        assert!(!format!("{context:?}").contains("private-fixture-password"));
        let script = RestorePostAction::Sql {
            script: "private-fixture-script".into(),
        };
        let procedure = RestorePostAction::Procedure {
            database: "master".into(),
            schema: "dbo".into(),
            name: "Check".into(),
            arguments: vec![RestoreProcedureArgument {
                name: "@value".into(),
                value: Some("private-fixture-value".into()),
            }],
        };
        assert!(!format!("{script:?}").contains("private-fixture-script"));
        assert!(!format!("{procedure:?}").contains("private-fixture-value"));
    }
}
