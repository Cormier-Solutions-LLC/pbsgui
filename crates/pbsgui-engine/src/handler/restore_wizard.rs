//! Reviewed SQL restore plans with a retained pre-image before any overwrite.
use super::*;
use crate::sql::{
    backupmeta::SqlBackupFile,
    probe::SqlClient,
    provision::{ident, literal},
};
use anyhow::ensure;
use pbsgui_ipc::{
    RestoreFailure, RestorePlacement, RestorePostAction, RestoreRecovery, SqlRestoreContext,
    SqlRestorePlan, SqlRestoreWizardAction,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{Mutex, OnceLock},
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct File {
    id: i32,
    logical: String,
    physical: String,
    is_log: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Database {
    id: i32,
    name: String,
    created: String,
    state: String,
    recovery: String,
    access: String,
    ag: bool,
    files: Vec<File>,
}
#[derive(Clone)]
struct Lease {
    binding: String,
    plan: SqlRestorePlan,
    target: Option<Database>,
    moves: Vec<SqlBackupFile>,
    procedure_revision: Option<Value>,
    expires: i64,
}
static LEASES: OnceLock<Mutex<BTreeMap<String, Lease>>> = OnceLock::new();
static TARGETS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
fn leases() -> &'static Mutex<BTreeMap<String, Lease>> {
    LEASES.get_or_init(Default::default)
}
fn target_key(server: &str, port: Option<u16>, database: &str) -> String {
    format!(
        "{}:{}:{}",
        server.trim().to_lowercase(),
        port.unwrap_or(1433),
        database.to_lowercase()
    )
}
pub fn target_busy(server: &str, port: Option<u16>, database: &str) -> bool {
    let key = target_key(server, port, database);
    TARGETS
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .contains(&key)
}
struct TargetGuard(String);
impl Drop for TargetGuard {
    fn drop(&mut self) {
        TARGETS
            .get_or_init(Default::default)
            .lock()
            .unwrap()
            .remove(&self.0);
    }
}
fn bind(context: &SqlRestoreContext, ctx: &SqlJobPbs) -> anyhow::Result<String> {
    let mut input = serde_json::to_value(context)?;
    if let Some(credentials) = input.get_mut("credentials").and_then(Value::as_object_mut) {
        credentials.remove("password");
    }
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(
            &json!({"context":input,"connection":ctx.conn,"repository":ctx.repo.to_string(),"backup_id":ctx.backup_id})
        )?)
    ))
}
fn valid_name(name: &str) -> anyhow::Result<()> {
    ensure!(
        !name.trim().is_empty() && name.len() <= 128 && !name.chars().any(char::is_control),
        "Enter a database name of at most 128 UTF-8 bytes"
    );
    Ok(())
}
pub(crate) fn local_path(path: &str) -> anyhow::Result<()> {
    let bytes = path.as_bytes();
    ensure!(
        bytes.len() >= 3
            && bytes.len() <= 4000
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/')
            && !path
                .chars()
                .any(|c| c.is_control() || "\"<>|?*".contains(c))
            && !path[3..].contains(':')
            && !path
                .split(['\\', '/'])
                .any(|p| p == ".." || p == "." || p.ends_with(' ') || p.ends_with('.')),
        "Choose an absolute local SQL-server path without traversal or wildcard characters"
    );
    Ok(())
}
fn child(directory: &str, name: &str) -> String {
    format!("{}\\{}", directory.trim_end_matches(['\\', '/']), name)
}
fn filename(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}
async fn resolve(store: &JobStore, context: &SqlRestoreContext) -> anyhow::Result<SqlJobPbs> {
    let mut ctx = sql_job_pbs(store, &context.job_id)?;
    valid_name(&context.database)?;
    if let Some(target) = &context.target_connection_id {
        ctx.conn = connstore::sql_connections()
            .get(target)
            .context("Saved target SQL connection was removed")?;
    }
    if context.use_saved_credentials {
        ensure!(
            context.credentials.is_none(),
            "Select either saved or temporary restore credentials"
        );
        ensure!(!matches!(ctx.conn.auth,SqlAuth::Integrated),"Saved integrated service credentials cannot be used for a remote administrative restore; supply a dedicated Windows or SQL administrator");
        ctx.password = secrets::get(&connstore::sql_secret_key(&ctx.conn.id))?;
    } else {
        let credentials = context
            .credentials
            .clone()
            .context("Enter one-time restore administrator credentials")?;
        ensure!(
            !matches!(credentials.auth, SqlAuth::Integrated),
            "Use explicit SQL or Windows restore administrator credentials"
        );
        ctx.conn.auth = credentials.auth;
        ctx.password = credentials.password;
    }
    preflight_restore_target(&ctx.conn, ctx.password.as_deref()).await?;
    ensure!(
        cfg!(windows),
        "The restore controller must run on Windows for VDI transport"
    );
    let mut client = connect(&ctx).await?;
    let machine = client
        .simple_query("SELECT CONVERT(nvarchar(256),SERVERPROPERTY('MachineName'))")
        .await?
        .into_row()
        .await?
        .and_then(|r| r.get::<&str, _>(0).map(str::to_owned))
        .context("SQL host identity is unavailable")?;
    if let Some(agent) = &ctx.conn.relay_agent {
        let service = crate::relay::server::global()
            .context("Backup service controller is unavailable")?
            .agents()
            .into_iter()
            .find(|a| a.name == *agent)
            .context("The selected SQL-host backup service is offline")?;
        ensure!(
            !service.incompatible && !crate::updates::relays::updating(agent),
            "The selected backup service must finish its update before restoring"
        );
        ensure!(
            crate::sql::provision::same_server(&machine, &service.host),
            "The selected backup service must run on the target SQL machine"
        );
    } else {
        let local = std::env::var("COMPUTERNAME").unwrap_or_default();
        ensure!(!local.is_empty() && crate::sql::provision::same_server(&machine, &local),
            "Select a backup service on the target SQL machine before restoring to a remote SQL server");
    }
    Ok(ctx)
}
async fn connect(ctx: &SqlJobPbs) -> anyhow::Result<SqlClient> {
    crate::sql::probe::connect(
        &ctx.conn.server,
        ctx.conn.port,
        &ctx.conn.auth,
        ctx.password.as_deref(),
        ctx.conn.trust_server_certificate.as_ref(),
    )
    .await
}
async fn inspect(client: &mut SqlClient) -> anyhow::Result<(Vec<Database>, Value)> {
    let results=client.simple_query("SELECT TOP (1000) database_id,name,CONVERT(varchar(33),create_date,126) AS created,state_desc,recovery_model_desc,user_access_desc,CONVERT(bit,CASE WHEN group_database_id IS NULL THEN 0 ELSE 1 END) AS ag FROM sys.databases ORDER BY name; SELECT TOP (16000) database_id,file_id,name,physical_name,type FROM sys.master_files ORDER BY database_id,file_id; SELECT CONVERT(nvarchar(4000),SERVERPROPERTY('InstanceDefaultDataPath')) AS data_dir,CONVERT(nvarchar(4000),SERVERPROPERTY('InstanceDefaultLogPath')) AS log_dir,CONVERT(nvarchar(4000),SERVERPROPERTY('InstanceDefaultBackupPath')) AS backup_dir,SUSER_SNAME() AS identity").await?.into_results().await?;
    ensure!(
        results.len() == 3,
        "SQL Server returned incomplete target metadata"
    );
    let mut databases = results[0]
        .iter()
        .map(|r| Database {
            id: r.get("database_id").unwrap_or(0),
            name: r.get::<&str, _>("name").unwrap_or("").into(),
            created: r.get::<&str, _>("created").unwrap_or("").into(),
            state: r.get::<&str, _>("state_desc").unwrap_or("").into(),
            recovery: r.get::<&str, _>("recovery_model_desc").unwrap_or("").into(),
            access: r.get::<&str, _>("user_access_desc").unwrap_or("").into(),
            ag: r.get("ag").unwrap_or(false),
            files: vec![],
        })
        .collect::<Vec<_>>();
    for row in &results[1] {
        if let Some(db) = databases
            .iter_mut()
            .find(|d| d.id == row.get::<i32, _>("database_id").unwrap_or(0))
        {
            db.files.push(File {
                id: row.get("file_id").unwrap_or(0),
                logical: row.get::<&str, _>("name").unwrap_or("").into(),
                physical: row.get::<&str, _>("physical_name").unwrap_or("").into(),
                is_log: row.get::<i32, _>("type") == Some(1),
            });
        }
    }
    let r = results[2]
        .first()
        .context("SQL instance directories are unavailable")?;
    let info = json!({"data_directory":r.get::<&str,_>("data_dir").unwrap_or(""),"log_directory":r.get::<&str,_>("log_dir").unwrap_or(""),"backup_directory":r.get::<&str,_>("backup_dir").unwrap_or(""),"identity":r.get::<&str,_>("identity").unwrap_or("")});
    Ok((databases, info))
}
async fn source_files(
    ctx: &SqlJobPbs,
    context: &SqlRestoreContext,
) -> anyhow::Result<Vec<SqlBackupFile>> {
    let files = match context.point {
        SqlRestorePoint::Full { backup_time } => {
            let (group, _) = backup::sql_group_and_archive(
                &ctx.backup_id,
                &context.database,
                SqlBackupType::Full,
            );
            download_sql_meta(ctx, &group, backup_time).await?.files
        }
        SqlRestorePoint::PointInTime { unix_time } => {
            let (full, _) = backup::sql_group_and_archive(
                &ctx.backup_id,
                &context.database,
                SqlBackupType::Full,
            );
            let (log, _) = backup::sql_group_and_archive(
                &ctx.backup_id,
                &context.database,
                SqlBackupType::Log,
            );
            let items = read_chain_items(ctx, &[&full, &log]).await?;
            let chain = crate::sql::backupmeta::select_chain(&items, unix_time);
            ensure!(!chain.is_empty(), "No full backup covers the chosen time");
            ensure_chain_reaches(&chain, unix_time)?;
            chain[0].meta.files.clone()
        }
    };
    ensure!(!files.is_empty(),"This backup has no saved logical-file metadata. File placement cannot be reviewed safely; use a backup that includes SQL file metadata");
    Ok(files)
}
fn placement(
    plan: &SqlRestorePlan,
    files: &[SqlBackupFile],
    target: Option<&Database>,
    info: &Value,
) -> anyhow::Result<Vec<SqlBackupFile>> {
    let mut output = Vec::new();
    let mut used = HashSet::new();
    if matches!(plan.placement, RestorePlacement::Existing) {
        let target = target.context("Existing structure requires an existing target database")?;
        ensure!(files.len()==target.files.len(),"The backup and target have different file counts. Configure explicit data/log directories instead");
        for file in files {
            let existing = target
                .files
                .iter()
                .find(|f| {
                    f.logical.eq_ignore_ascii_case(&file.logical)
                        && f.is_log == file.is_log
                        && !used.contains(&f.id)
                })
                .or_else(|| {
                    target
                        .files
                        .iter()
                        .find(|f| f.is_log == file.is_log && !used.contains(&f.id))
                })
                .context("Existing database structure cannot accommodate the backup file types")?;
            used.insert(existing.id);
            output.push(SqlBackupFile {
                logical: file.logical.clone(),
                physical: existing.physical.clone(),
                is_log: file.is_log,
            });
        }
    } else {
        let (data, log) = match &plan.placement {
            RestorePlacement::Directories { data, log } => (data.as_str(), log.as_str()),
            _ => (
                info["data_directory"].as_str().unwrap_or(""),
                info["log_directory"].as_str().unwrap_or(""),
            ),
        };
        local_path(data)?;
        local_path(log)?;
        for (index, file) in files.iter().enumerate() {
            let path = child(
                if file.is_log { log } else { data },
                &format!(
                    "{}_{}_{}.{}",
                    filename(&plan.target_database),
                    index + 1,
                    filename(&file.logical),
                    if file.is_log {
                        "ldf"
                    } else if index == 0 {
                        "mdf"
                    } else {
                        "ndf"
                    }
                ),
            );
            output.push(SqlBackupFile {
                logical: file.logical.clone(),
                physical: path,
                is_log: file.is_log,
            });
        }
    }
    let mut names = HashSet::new();
    for file in &output {
        local_path(&file.physical)?;
        ensure!(
            names.insert(file.physical.to_lowercase()),
            "Two backup files map to the same physical target path"
        );
    }
    Ok(output)
}
async fn directory(client: &mut SqlClient, path: &str) -> anyhow::Result<Value> {
    local_path(path)?;
    let mut query=tiberius::Query::new("DECLARE @entries TABLE(name nvarchar(512),depth int,is_file bit); INSERT @entries EXEC master.sys.xp_dirtree @P1,1,1; SELECT TOP(1000) name FROM @entries WHERE is_file=0 ORDER BY name");
    query.bind(path);
    let rows = query.query(client).await?.into_first_result().await?;
    Ok(
        json!({"path":path,"directories":rows.iter().filter_map(|r|r.get::<&str,_>("name")).filter(|n|!n.contains(['\\','/'])&&*n!=".."&&*n!=".").map(|n|json!({"name":n,"path":child(path,n)})).collect::<Vec<_>>()}),
    )
}
async fn procedures(client: &mut SqlClient, database: &str, target: &str) -> anyhow::Result<Value> {
    valid_name(database)?;
    ensure!(
        !database.eq_ignore_ascii_case(target),
        "Choose a procedure database other than the database being restored"
    );
    let sql=format!("SELECT TOP(1000) p.object_id,s.name AS schema_name,p.name,CONVERT(varchar(33),p.modify_date,126) AS modified FROM {db}.sys.procedures p JOIN {db}.sys.schemas s ON s.schema_id=p.schema_id ORDER BY s.name,p.name; SELECT TOP(16000) p.object_id,p.name,p.parameter_id,p.is_output,t.name AS type_name,t.is_table_type FROM {db}.sys.parameters p JOIN {db}.sys.types t ON p.user_type_id=t.user_type_id WHERE p.parameter_id>0 ORDER BY p.object_id,p.parameter_id",db=ident(database));
    let results = client.simple_query(sql).await?.into_results().await?;
    ensure!(results.len() == 2, "Procedure metadata is unavailable");
    let rows=results[0].iter().map(|r|{let object=r.get::<i32,_>("object_id").unwrap_or(0);let parameters=results[1].iter().filter(|p|p.get::<i32,_>("object_id")==Some(object)).map(|p|json!({"name":p.get::<&str,_>("name").unwrap_or(""),"output":p.get::<bool,_>("is_output").unwrap_or(false),"type":p.get::<&str,_>("type_name").unwrap_or(""),"table_type":p.get::<bool,_>("is_table_type").unwrap_or(false)})).collect::<Vec<_>>();json!({"modified":r.get::<&str,_>("modified").unwrap_or(""),"id":object,"schema":r.get::<&str,_>("schema_name").unwrap_or("dbo"),"name":r.get::<&str,_>("name").unwrap_or(""),"parameters":parameters})}).collect::<Vec<_>>();
    Ok(json!({"procedures":rows}))
}
fn output_type(parameter: &Value) -> anyhow::Result<&'static str> {
    Ok(match parameter["type"].as_str().unwrap_or("") {
        "int"=>"int", "bigint"=>"bigint", "smallint"=>"smallint", "tinyint"=>"tinyint", "bit"=>"bit",
        "float"=>"float", "real"=>"real", "money"=>"money", "smallmoney"=>"smallmoney",
        "date"=>"date", "datetime"=>"datetime", "datetime2"=>"datetime2(7)", "datetimeoffset"=>"datetimeoffset(7)",
        "time"=>"time(7)", "uniqueidentifier"=>"uniqueidentifier", "nvarchar"|"nchar"=>"nvarchar(max)",
        "varchar"|"char"=>"varchar(max)", "varbinary"|"binary"=>"varbinary(max)", "xml"=>"xml",
        _=>anyhow::bail!("This output parameter needs an explicit SQL type declaration. Use a custom T-SQL batch")
    })
}
async fn post_sql(client: &mut SqlClient, plan: &SqlRestorePlan) -> anyhow::Result<Option<String>> {
    match &plan.post_action {
        RestorePostAction::None => Ok(None),
        RestorePostAction::Sql { script } => {
            ensure!(
                !script.trim().is_empty() && script.len() <= 65536 && !script.contains('\0'),
                "Enter a T-SQL batch of at most 64 KiB (GO batch separators are not supported)"
            );
            Ok(Some(format!(
                "USE {};\n{}",
                ident(&plan.target_database),
                script
            )))
        }
        RestorePostAction::Procedure {
            database,
            schema,
            name,
            arguments,
        } => {
            let list = procedures(client, database, &plan.target_database).await?;
            let procedure = list["procedures"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["schema"].as_str() == Some(schema) && p["name"].as_str() == Some(name))
                .context("Selected procedure no longer exists; review it again")?;
            ensure!(arguments.len() <= 256, "Too many procedure arguments");
            let mut used = HashSet::new();
            let mut declarations = String::new();
            let mut assignments = vec![];
            for (index, arg) in arguments.iter().enumerate() {
                ensure!(
                    used.insert(arg.name.to_lowercase()),
                    "Duplicate procedure argument"
                );
                let parameter = procedure["parameters"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|p| {
                        p["name"]
                            .as_str()
                            .is_some_and(|n| n.eq_ignore_ascii_case(&arg.name))
                    })
                    .context("A selected procedure parameter no longer exists")?;
                ensure!(
                    parameter["table_type"] != true,
                    "Use a custom T-SQL batch for table-valued parameters"
                );
                ensure!(
                    arg.value
                        .as_ref()
                        .is_none_or(|v| v.len() <= 16000 && !v.contains('\0')),
                    "Procedure value is too long"
                );
                let value = arg
                    .value
                    .as_deref()
                    .map(literal)
                    .unwrap_or_else(|| "NULL".into());
                let pname = parameter["name"].as_str().unwrap();
                ensure!(
                    pname.starts_with('@')
                        && pname.len() <= 128
                        && pname[1..]
                            .chars()
                            .all(|c| c.is_alphanumeric() || "_#$".contains(c)),
                    "Unsupported procedure parameter name; use a custom T-SQL batch"
                );
                if parameter["output"] == true {
                    declarations.push_str(&format!(
                        "DECLARE @pbsgui_out_{index} {}={value};\n",
                        output_type(parameter)?
                    ));
                    assignments.push(format!("{pname}=@pbsgui_out_{index} OUTPUT"));
                } else {
                    assignments.push(format!("{pname}={value}"));
                }
            }
            Ok(Some(format!(
                "{declarations}EXEC {}.{}.{} {};",
                ident(database),
                ident(schema),
                ident(name),
                assignments.join(",")
            )))
        }
    }
}
async fn procedure_revision(
    client: &mut SqlClient,
    plan: &SqlRestorePlan,
) -> anyhow::Result<Option<Value>> {
    if let RestorePostAction::Procedure {
        database,
        schema,
        name,
        ..
    } = &plan.post_action
    {
        let list = procedures(client, database, &plan.target_database).await?;
        Ok(Some(
            list["procedures"]
                .as_array()
                .context("Procedure metadata is unavailable")?
                .iter()
                .find(|p| p["schema"].as_str() == Some(schema) && p["name"].as_str() == Some(name))
                .context("Selected procedure no longer exists")?
                .clone(),
        ))
    } else {
        Ok(None)
    }
}
pub async fn query(
    store: &JobStore,
    context: SqlRestoreContext,
    action: SqlRestoreWizardAction,
) -> anyhow::Result<Value> {
    let ctx = resolve(store, &context).await?;
    let mut client = connect(&ctx).await?;
    match action {
        SqlRestoreWizardAction::Browse { path } => directory(&mut client, &path).await,
        SqlRestoreWizardAction::Procedures {
            database,
            target_database,
        } => procedures(&mut client, &database, &target_database).await,
        SqlRestoreWizardAction::Inspect => {
            let (dbs, info) = inspect(&mut client).await?;
            let drives = client
                .simple_query("EXEC master.sys.xp_fixeddrives")
                .await?
                .into_first_result()
                .await?
                .iter()
                .filter_map(|r| r.get::<&str, _>(0).map(|s| format!("{s}:\\")))
                .collect::<Vec<_>>();
            Ok(
                json!({"databases":dbs,"instance":info,"drives":drives,"server":ctx.conn.server,"identity":ctx.conn.auth}),
            )
        }
        SqlRestoreWizardAction::Preview { plan } => {
            valid_name(&plan.target_database)?;
            ensure!(
                !["master", "model", "msdb", "tempdb"]
                    .contains(&plan.target_database.to_ascii_lowercase().as_str()),
                "System databases require their dedicated SQL Server recovery procedure"
            );
            let (databases, info) = inspect(&mut client).await?;
            let target = databases
                .iter()
                .find(|d| d.name.eq_ignore_ascii_case(&plan.target_database))
                .cloned();
            ensure!(
                plan.overwrite == target.is_some(),
                "The target database changed: choose create or overwrite again"
            );
            if let Some(target) = &target {
                ensure!(
                    target.id > 4 && target.state == "ONLINE" && !target.ag,
                    "The target must be an online user database outside an Availability Group"
                );
                let folder = plan.safety_directory.as_deref().unwrap_or("");
                local_path(folder)?;
            }
            let files = source_files(&ctx, &context).await?;
            let moves = placement(&plan, &files, target.as_ref(), &info)?;
            for file in &moves {
                ensure!(
                    !databases
                        .iter()
                        .filter(|d| !d.name.eq_ignore_ascii_case(&plan.target_database))
                        .flat_map(|d| &d.files)
                        .any(|f| f.physical.eq_ignore_ascii_case(&file.physical)),
                    "A destination file belongs to a different database; select another directory"
                );
            }
            check_paths(&mut client, &plan, &moves, target.as_ref()).await?;
            let _ = post_sql(&mut client, &plan).await?;
            let procedure_revision = procedure_revision(&mut client, &plan).await?;
            let token = uuid::Uuid::new_v4().to_string();
            let now = unix_now();
            let mut leases = leases().lock().unwrap();
            leases.retain(|_, v| v.expires >= now);
            ensure!(
                leases.len() < 64,
                "Too many restore reviews; retry after they expire"
            );
            leases.insert(
                token.clone(),
                Lease {
                    binding: bind(&context, &ctx)?,
                    plan: plan.clone(),
                    target: target.clone(),
                    moves: moves.clone(),
                    procedure_revision,
                    expires: now + 600,
                },
            );
            Ok(
                json!({"preview_token":token,"server":ctx.conn.server,"target":target,"plan":{"target_database":plan.target_database,"overwrite":plan.overwrite,"recovery":plan.recovery,"failure":plan.failure,"safety_directory":plan.safety_directory,"post_action":match plan.post_action{RestorePostAction::None=>"none",RestorePostAction::Sql{..}=>"sql",RestorePostAction::Procedure{..}=>"procedure"}},"files":moves,"message":"Review passed. No backup or restore has started. An overwrite will first create and verify a retained safety backup."}),
            )
        }
    }
}

async fn path_state(client: &mut SqlClient, path: &str) -> anyhow::Result<(bool, bool)> {
    local_path(path)?;
    let mut query=tiberius::Query::new("DECLARE @result TABLE(file_exists int,is_directory int,parent_exists int); INSERT @result EXEC master.sys.xp_fileexist @P1; SELECT file_exists,is_directory FROM @result");
    query.bind(path);
    let row = query
        .query(client)
        .await?
        .into_row()
        .await?
        .context("SQL file access check returned no result")?;
    Ok((
        row.get::<i32, _>(0) == Some(1),
        row.get::<i32, _>(1) == Some(1),
    ))
}
async fn check_paths(
    client: &mut SqlClient,
    plan: &SqlRestorePlan,
    moves: &[SqlBackupFile],
    target: Option<&Database>,
) -> anyhow::Result<()> {
    let mut checked = HashSet::new();
    for file in moves {
        let directory = file
            .physical
            .rsplit_once(['\\', '/'])
            .context("A destination file needs a directory")?
            .0;
        let directory = if directory.len() == 2 && directory.ends_with(':') {
            format!("{directory}\\")
        } else {
            directory.to_owned()
        };
        if checked.insert(directory.to_lowercase()) {
            ensure!(path_state(client,&directory).await?.1,"A destination directory does not exist or is not visible to the SQL service account: {directory}");
        }
        if !target.is_some_and(|d| {
            d.files
                .iter()
                .any(|f| f.physical.eq_ignore_ascii_case(&file.physical))
        }) {
            let state = path_state(client, &file.physical).await?;
            ensure!(
                !state.0 && !state.1,
                "A proposed destination file already exists outside the target database: {}",
                file.physical
            );
        }
    }
    if target.is_some() {
        let safety = plan
            .safety_directory
            .as_deref()
            .context("Choose the safety-backup directory")?;
        ensure!(
            path_state(client, safety).await?.1,
            "The safety-backup directory is not visible to the SQL service account"
        );
    }
    Ok(())
}
async fn steps(
    ctx: &SqlJobPbs,
    context: &SqlRestoreContext,
) -> anyhow::Result<(Vec<(bool, SessionParams, String)>, Option<i64>)> {
    match context.point {
        SqlRestorePoint::Full { backup_time } => {
            let (group, archive) = backup::sql_group_and_archive(
                &ctx.backup_id,
                &context.database,
                SqlBackupType::Full,
            );
            Ok((
                vec![(
                    false,
                    SessionParams::from_repository(
                        &ctx.repo,
                        ctx.secret.clone(),
                        &ctx.fingerprint,
                        SQL_BACKUP_TYPE,
                        &group,
                        backup_time,
                    )?,
                    archive,
                )],
                None,
            ))
        }
        SqlRestorePoint::PointInTime { unix_time } => {
            let (full, _) = backup::sql_group_and_archive(
                &ctx.backup_id,
                &context.database,
                SqlBackupType::Full,
            );
            let (log, _) = backup::sql_group_and_archive(
                &ctx.backup_id,
                &context.database,
                SqlBackupType::Log,
            );
            let items = read_chain_items(ctx, &[&full, &log]).await?;
            let chain = crate::sql::backupmeta::select_chain(&items, unix_time);
            ensure!(!chain.is_empty(), "No full backup covers the selected time");
            ensure_chain_reaches(&chain, unix_time)?;
            let mut steps = vec![];
            for item in chain {
                let (group, archive) = backup::sql_group_and_archive(
                    &ctx.backup_id,
                    &context.database,
                    if item.meta.is_log() {
                        SqlBackupType::Log
                    } else {
                        SqlBackupType::Full
                    },
                );
                steps.push((
                    item.meta.is_log(),
                    SessionParams::from_repository(
                        &ctx.repo,
                        ctx.secret.clone(),
                        &ctx.fingerprint,
                        SQL_BACKUP_TYPE,
                        &group,
                        item.snapshot_time,
                    )?,
                    archive,
                ));
            }
            Ok((steps, Some(unix_time)))
        }
    }
}
async fn command(
    client: &mut SqlClient,
    ctx: &SqlJobPbs,
    run: &crate::tasks::Run,
    database: &str,
    operation: &'static str,
    sql: String,
) -> anyhow::Result<()> {
    let timeout = crate::sql::settings::timeout(ctx.conn.backup_timeout_seconds)?;
    let monitor =
        crate::sql::progress::Monitor::command(&run.record.group, database, &run.events, operation);
    client.set_info_handler(monitor.handler());
    let result = monitor
        .during(async {
            client.simple_query_with_timeout(sql, timeout).await?;
            Ok::<_, anyhow::Error>(())
        })
        .await;
    client.clear_info_handler();
    result
}
fn restore_preimage_sql(target: &Database, path: &str) -> String {
    let moves = target
        .files
        .iter()
        .map(|file| {
            format!(
                ", MOVE {} TO {}",
                literal(&file.logical),
                literal(&file.physical)
            )
        })
        .collect::<String>();
    format!("USE [master]; IF DB_ID({db_name}) IS NOT NULL ALTER DATABASE {db} SET SINGLE_USER WITH ROLLBACK IMMEDIATE; RESTORE DATABASE {db} FROM DISK={path} WITH REPLACE,RECOVERY,CHECKSUM{moves},STATS=5; ALTER DATABASE {db} SET RECOVERY {recovery}; ALTER DATABASE {db} SET {access};",db=ident(&target.name),db_name=literal(&target.name),path=literal(path),recovery=if ["FULL","SIMPLE","BULK_LOGGED"].contains(&target.recovery.as_str()){&target.recovery}else{"FULL"},access=if ["MULTI_USER","SINGLE_USER","RESTRICTED_USER"].contains(&target.access.as_str()){&target.access}else{"MULTI_USER"})
}
fn require_verified_safety(
    record: &Value,
    target: &Database,
    file: &str,
    server: &str,
) -> anyhow::Result<()> {
    ensure!(
        record["verified"] == true
            && record["safety_file"].as_str() == Some(file)
            && record["server"].as_str() == Some(server)
            && record["database"] == serde_json::to_value(target)?,
        "Overwrite refused: the exact target has no durably recorded, verified safety backup"
    );
    Ok(())
}
async fn failed_action(
    ctx: &SqlJobPbs,
    run: &crate::tasks::Run,
    lease: &Lease,
    safety: Option<&str>,
    post: bool,
) -> anyhow::Result<String> {
    let mut fresh = connect(ctx).await.context("Unable to open a fresh administrative recovery session; inspect the retained safety backup before retrying")?;
    let client = &mut fresh;
    let db = ident(&lease.plan.target_database);
    let description = if post {
        "Post-restore script or stored procedure failed"
    } else {
        "SQL restore failed"
    };
    match lease.plan.failure {
        RestoreFailure::Revert=>{
            run.stage("revert","Reverting to the retained safety backup");
            if let Some(target)=&lease.target {let safety=safety.context("No verified safety backup is available; the target was not overwritten")?;
                if let Err(error)=command(client,ctx,run,&target.name,"RECOVERY",restore_preimage_sql(target,safety)).await {let _=client.simple_query(format!("ALTER DATABASE {db} SET OFFLINE WITH ROLLBACK IMMEDIATE")).await;return Err(error.context(format!("{description}; automatic recovery failed. The safety backup is retained at {safety}; inspect the database before making it available")));}
                anyhow::bail!("{description}. The previous database contents and file placement were restored from the retained safety backup at {safety}")
            } else {
                let owned=client.simple_query(format!("SELECT CONVERT(nvarchar(64),value) FROM {}.sys.extended_properties WHERE class=0 AND name=N'PBSGuiRestoreOwner'",ident(&lease.plan.target_database))).await?.into_row().await?.and_then(|r|r.get::<&str,_>(0).map(str::to_owned));
                if owned.as_deref()!=Some(run.record.id.as_str()){let _=client.simple_query(format!("ALTER DATABASE {db} SET OFFLINE WITH ROLLBACK IMMEDIATE")).await;anyhow::bail!("{description}. Automatic removal could not verify this task's ownership of the new database. Inspect the retained recovery record before removing or enabling it");}
                // Drop only a database bearing this restore attempt's ownership marker.
                client.simple_query(format!("USE [master]; IF DB_ID({name}) IS NOT NULL BEGIN ALTER DATABASE {db} SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE {db}; END",name=literal(&lease.plan.target_database))).await?.into_results().await?;
                anyhow::bail!("{description}. The database created by this restore was removed; existing source and destination backups were preserved")
            }
        }
        RestoreFailure::Offline=>{client.simple_query(format!("ALTER DATABASE {db} SET OFFLINE WITH ROLLBACK IMMEDIATE")).await?.into_results().await?;anyhow::bail!("{description}. The target database was taken offline; safety backups are retained")},
        RestoreFailure::Ignore if post=>{client.simple_query(format!("ALTER DATABASE {db} SET MULTI_USER")).await?.into_results().await?;Ok("warning: Restore completed, but its post-restore action failed. The database remains available; a notification was requested and any safety backup was retained".into())},
        RestoreFailure::Ignore=>anyhow::bail!("{description}. No successful restore is claimed. Inspect the database state; its safety backup and recovery record were retained"),
    }
}
async fn work(
    ctx: &SqlJobPbs,
    context: &SqlRestoreContext,
    lease: &Lease,
    run: &mut crate::tasks::Run,
) -> anyhow::Result<String> {
    let mut client = connect(ctx).await?;
    let (databases, info) = inspect(&mut client).await?;
    let current = databases
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case(&lease.plan.target_database))
        .cloned();
    ensure!(current==lease.target,"Target identity, state, files or recovery settings changed after review; no restore was started");
    let files = source_files(ctx, context).await?;
    let moves = placement(&lease.plan, &files, current.as_ref(), &info)?;
    ensure!(
        serde_json::to_value(&moves)? == serde_json::to_value(&lease.moves)?,
        "Backup file metadata changed after review"
    );
    check_paths(&mut client, &lease.plan, &moves, current.as_ref()).await?;
    let post = post_sql(&mut client, &lease.plan).await?;
    ensure!(
        procedure_revision(&mut client, &lease.plan).await? == lease.procedure_revision,
        "The selected procedure changed after review; preview the restore again"
    );
    let (steps, target_unix) = steps(ctx, context).await?;
    ensure!(
        steps.len() <= 4096,
        "The selected restore chain exceeds the reviewed phase limit"
    );
    let mut phases = vec![("prepare".to_owned(), "Restore preflight".to_owned())];
    if current.is_some() {
        phases.extend([
            ("safety".into(), "Safety backup".into()),
            ("safety_verify".into(), "Safety verification".into()),
        ]);
    } else {
        phases.push(("reserve".into(), "Reserve new database".into()));
    }
    for index in 0..steps.len() {
        phases.push((
            format!("restore_{index}"),
            if index == 0 {
                "Restore full backup".into()
            } else {
                format!("Replay transaction log {index}/{}", steps.len() - 1)
            },
        ));
    }
    phases.push(("recovery_model".into(), "Recovery model".into()));
    if post.is_some() {
        phases.push(("post".into(), "Post-restore action".into()));
    }
    phases.extend([
        ("revert".into(), "Failure recovery (if required)".into()),
        ("finish".into(), "Finalize".into()),
    ]);
    crate::joblog::logs().task_phases(
        &run.record.id,
        phases
            .into_iter()
            .map(|(key, name)| pbsgui_ipc::JobPhaseTiming {
                key,
                name,
                seconds: 0,
            })
            .collect(),
    );
    // A concurrent backup of the target would invalidate its log-chain assumptions.
    for running in backup::running_snapshot() {
        if let Some(job) = crate::jobstore::JobStore::load().get(&running.job_id) {
            if let JobSource::Sql {
                connection_id,
                databases,
                ..
            } = &job.source
            {
                if let Some(connection) = connstore::sql_connections().get(connection_id) {
                    ensure!(
                        !(connection.server.eq_ignore_ascii_case(&ctx.conn.server)
                            && connection.port.unwrap_or(1433) == ctx.conn.port.unwrap_or(1433)
                            && databases
                                .iter()
                                .any(|d| d.eq_ignore_ascii_case(&lease.plan.target_database))),
                        "A backup of the target database is running; wait before restoring"
                    );
                }
            }
        }
    }
    let target_name = &lease.plan.target_database;
    let db = ident(target_name);
    let mut safety = None;
    if let Some(target) = &current {
        let file = child(
            lease
                .plan
                .safety_directory
                .as_deref()
                .context("Choose a safety-backup folder")?,
            &format!("PBSGui-restore-safety-{}.bak", run.record.id),
        );
        let state = path_state(&mut client, &file).await?;
        ensure!(
            !state.0 && !state.1,
            "The generated safety-backup path is already in use"
        );
        run.recovery(json!({"database":target,"server":ctx.conn.server,"safety_file":file,"verified":false,"message":"No overwrite is allowed before the safety backup is verified"}))?;
        run.stage(
            "safety",
            "Creating a copy-only safety backup of the existing target",
        );
        client
            .simple_query(format!(
                "ALTER DATABASE {db} SET RESTRICTED_USER WITH ROLLBACK IMMEDIATE"
            ))
            .await?
            .into_results()
            .await?;
        let prepare=async {
            command(&mut client,ctx,run,target_name,"BACKUP",format!("BACKUP DATABASE {db} TO DISK={} WITH COPY_ONLY,CHECKSUM,NAME={},STATS=5",literal(&file),literal(&format!("PBSGui restore safety {}",run.record.id)))).await?;
            run.stage("safety_verify","Verifying the retained safety backup");
            command(&mut client,ctx,run,target_name,"VERIFY",format!("RESTORE VERIFYONLY FROM DISK={} WITH CHECKSUM,STATS=5",literal(&file))).await?;
            let header=client.simple_query(format!("RESTORE HEADERONLY FROM DISK={}",literal(&file))).await?.into_row().await?.context("The safety backup has no header")?;
            ensure!(header.get::<&str,_>("DatabaseName").is_some_and(|name|name.eq_ignore_ascii_case(target_name))&&header.get::<&str,_>("BackupName")==Some(format!("PBSGui restore safety {}",run.record.id).as_str()),"The safety-backup header does not identify this restore attempt");
            let (after, _) = inspect(&mut client).await?;
            let mut expected = target.clone(); expected.access = "RESTRICTED_USER".into();
            ensure!(after.iter().find(|d|d.id == target.id) == Some(&expected),
                "Target identity, file layout or recovery settings changed while creating the safety copy");
            run.recovery(json!({"database":target,"server":ctx.conn.server,"safety_file":file,"verified":true,"manual_recovery_sql":restore_preimage_sql(target,&file)}))?;Ok::<_,anyhow::Error>(())
        }.await;
        if let Err(error) = prepare {
            let access = if ["MULTI_USER", "SINGLE_USER", "RESTRICTED_USER"]
                .contains(&target.access.as_str())
            {
                &target.access
            } else {
                "MULTI_USER"
            };
            drop(client);
            if let Ok(mut recovery_client) = connect(ctx).await {
                let _ = recovery_client
                    .simple_query(format!("ALTER DATABASE {db} SET {access}"))
                    .await;
            }
            return Err(error.context("Safety backup was not verified. No overwrite was started; inspect the retained task recovery record"));
        }
        safety = Some(file);
    } else {
        // Reserve a new name atomically before a WITH REPLACE restore can be issued.
        run.stage(
            "reserve",
            "Reserving the new database name and reviewed file paths",
        );
        run.recovery(json!({"creation_planned":true,"server":ctx.conn.server,"database_name":target_name,"task_id":run.record.id}))?;
        let mut data = vec![];
        let mut logs = vec![];
        for file in &moves {
            let spec = format!(
                "(NAME={},FILENAME={})",
                literal(&file.logical),
                literal(&file.physical)
            );
            if file.is_log {
                logs.push(spec)
            } else {
                data.push(spec)
            }
        }
        ensure!(
            !data.is_empty() && !logs.is_empty(),
            "The reviewed backup must include data and log files"
        );
        client.simple_query(format!("CREATE DATABASE {db} ON PRIMARY {} LOG ON {}; ALTER DATABASE {db} SET RESTRICTED_USER WITH ROLLBACK IMMEDIATE",data.join(","),logs.join(","))).await?.into_results().await?;
        run.recovery(json!({"created_by_task":true,"server":ctx.conn.server,"database_name":target_name,"task_id":run.record.id,"message":"This run reserved a new database; existing databases and destination backups were not removed"}))?;
        owner_marker(&mut client, target_name, &run.record.id).await?;
    }
    if let Some(target) = &current {
        require_verified_safety(
            run.record
                .recovery
                .as_ref()
                .context("Safety recovery record is missing")?,
            target,
            safety.as_deref().context("Safety backup path is missing")?,
            &ctx.conn.server,
        )?;
    }
    // Release the administrative metadata connection before VDI opens its own SQL session.
    drop(client);
    let restored = crate::sql::vdi::restore_planned(
        &ctx.conn,
        ctx.password.as_deref(),
        target_name,
        steps,
        ctx.crypt.clone(),
        &moves,
        target_unix,
        &run.events,
        &run.record.group,
    )
    .await;
    let mut client = connect(ctx).await?;
    if let Err(error) = restored {
        run.emit(Reply::Log {
            line: format!(
                "SQL restore did not complete: {}",
                error.to_string().chars().take(1024).collect::<String>()
            ),
        });
        drop(client);
        return failed_action(ctx, run, lease, safety.as_deref(), false).await;
    }
    run.stage(
        "recovery_model",
        "Applying the selected database recovery model",
    );
    let recovery = match lease.plan.recovery {
        RestoreRecovery::Full => "FULL",
        RestoreRecovery::Simple => "SIMPLE",
    };
    if let Err(error) = command(
        &mut client,
        ctx,
        run,
        target_name,
        "CONFIGURE",
        format!("ALTER DATABASE {db} SET RECOVERY {recovery}"),
    )
    .await
    {
        run.emit(Reply::Log {
            line: format!(
                "Recovery configuration failed: {}",
                error.to_string().chars().take(1024).collect::<String>()
            ),
        });
        drop(client);
        return failed_action(ctx, run, lease, safety.as_deref(), false).await;
    }
    if current.is_none() {
        owner_marker(&mut client, target_name, &run.record.id).await?;
    }
    if let Some(sql) = post {
        run.stage("post", "Running the reviewed post-restore action");
        // Do not log script text, argument values, SQL PRINT output or custom error text.
        let result = client
            .simple_query_with_timeout(
                sql,
                crate::sql::settings::timeout(ctx.conn.backup_timeout_seconds)?,
            )
            .await;
        let clean_transaction = if result.is_ok() {
            (async {
                Ok::<_, anyhow::Error>(
                    client
                        .simple_query(
                            "SELECT @@TRANCOUNT AS transactions, XACT_STATE() AS transaction_state",
                        )
                        .await?
                        .into_row()
                        .await?
                        .is_some_and(|r| {
                            r.get::<i32, _>("transactions") == Some(0)
                                && r.get::<i32, _>("transaction_state") == Some(0)
                        }),
                )
            })
            .await
            .unwrap_or(false)
        } else {
            false
        };
        if !clean_transaction {
            drop(client);
            return failed_action(ctx, run, lease, safety.as_deref(), true).await;
        }
    }
    run.stage(
        "finish",
        "Restore completed; retaining safety and task history",
    );
    client
        .simple_query(format!("ALTER DATABASE {db} SET MULTI_USER"))
        .await?
        .into_results()
        .await?;
    Ok(format!("Restored [{target_name}] with {recovery} recovery. {}",safety.map(|p|format!("Safety backup retained at {p}. Take a fresh full backup before relying on a new log chain.")).unwrap_or_else(||"Created a new database; existing destination backups were preserved.".into())))
}
async fn owner_marker(client: &mut SqlClient, database: &str, id: &str) -> anyhow::Result<()> {
    client.simple_query(format!("USE {}; IF EXISTS(SELECT 1 FROM sys.extended_properties WHERE class=0 AND name=N'PBSGuiRestoreOwner') EXEC sys.sp_updateextendedproperty @name=N'PBSGuiRestoreOwner',@value={}; ELSE EXEC sys.sp_addextendedproperty @name=N'PBSGuiRestoreOwner',@value={}; USE [master];",ident(database),literal(id),literal(id))).await?.into_results().await?;
    Ok(())
}
pub async fn execute(
    store: Arc<JobStore>,
    context: SqlRestoreContext,
    token: String,
    mut responder: Responder,
) {
    let setup = async {
        let lease = leases()
            .lock()
            .unwrap()
            .get(&token)
            .cloned()
            .context("Review the restore plan before running it")?;
        ensure!(
            lease.expires >= unix_now(),
            "Restore review expired; preview again"
        );
        let ctx = resolve(&store, &context).await?;
        ensure!(
            bind(&context, &ctx)? == lease.binding,
            "Target connection or restore identity changed after review"
        );
        let key = target_key(&ctx.conn.server, ctx.conn.port, &lease.plan.target_database);
        ensure!(
            TARGETS
                .get_or_init(Default::default)
                .lock()
                .unwrap()
                .insert(key.clone()),
            "A restore of this target is already running"
        );
        let guard = TargetGuard(key);
        ensure!(
            leases().lock().unwrap().remove(&token).is_some(),
            "This restore review was already used"
        );
        Ok::<_, anyhow::Error>((ctx, lease, guard))
    }
    .await;
    let (ctx, lease, _target_guard) = match setup {
        Ok(value) => value,
        Err(error) => {
            let _ = responder
                .send(&Reply::Error {
                    message: format!("{error:#}"),
                })
                .await;
            return;
        }
    };
    let (events, mut receiver) = mpsc::channel::<Reply>(128);
    let name = format!(
        "Restore {} on {}",
        lease.plan.target_database, ctx.conn.server
    );
    let workload = format!("{:x}",Sha256::digest(serde_json::to_vec(&json!({
        "job":context.job_id,"source_database":context.database,"server":ctx.conn.server,
        "target":lease.plan.target_database,"recovery":lease.plan.recovery,"overwrite":lease.plan.overwrite,
        "placement":lease.plan.placement,"point_kind":match context.point {SqlRestorePoint::Full{..}=>"full",_=>"point_in_time"},
        "post_kind":match lease.plan.post_action {RestorePostAction::None=>"none",RestorePostAction::Sql{..}=>"sql",_=>"procedure"}
    })).unwrap_or_default()));
    let phases = [
        ("prepare", "Restore preflight"),
        ("safety", "Safety backup"),
        ("safety_verify", "Safety verification"),
        ("restore", "Restore data"),
        ("recovery_model", "Recovery model"),
        ("post", "Post-restore action"),
        ("revert", "Failure recovery"),
        ("finish", "Finalize"),
    ];
    let mut run = match crate::tasks::Run::begin(
        "sql_restore",
        &name,
        Some(context.job_id.clone()),
        &workload,
        &phases,
        events,
    ) {
        Ok(run) => run,
        Err(error) => {
            let _ = responder
                .send(&Reply::Error {
                    message: format!("Cannot retain the restore task record: {error:#}"),
                })
                .await;
            return;
        }
    };
    let forward = tokio::spawn(async move {
        let mut connected = true;
        while let Some(reply) = receiver.recv().await {
            if connected
                && !matches!(
                    tokio::time::timeout(Duration::from_secs(2), responder.send(&reply)).await,
                    Ok(Ok(()))
                )
            {
                connected = false;
            }
        }
    });
    run.stage(
        "prepare",
        "Rechecking the reviewed target and restore source",
    );
    let result = work(&ctx, &context, &lease, &mut run).await;
    let (success, message) = match result {
        Ok(message) => (true, message),
        Err(error) => (false, format!("{error:#}")),
    };
    let message = if let Some(password) = &ctx.password {
        if !password.is_empty() {
            message.replace(password, "[redacted]")
        } else {
            message
        }
    } else {
        message
    };
    let warning = message.starts_with("warning:");
    if let Err(error) = run.finish(success, &message) {
        tracing::error!("Could not persist the restore outcome: {error:#}");
    }
    let _ = forward.await;
    let databases = vec![lease.plan.target_database];
    tokio::spawn(async move {
        let outcome = notify::JobOutcome {
            job_name: &name,
            kind: "SQL restore",
            databases: &databases,
            success,
            status: if warning {
                "warning"
            } else if success {
                "ok"
            } else {
                "error"
            },
            message: &message,
            stats: None,
        };
        if warning {
            notify::restore_warning(outcome).await;
        } else {
            notify::job_finished(outcome).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overwrite_gate_requires_the_exact_verified_durable_preimage() {
        let target = target();
        let file = "B:\\Backups\\task.bak";
        let good = json!({"database":target,"server":"SQL01","safety_file":file,"verified":true});
        assert!(require_verified_safety(&good, &target, file, "SQL01").is_ok());
        for field in ["database", "server", "safety_file", "verified"] {
            let mut changed = good.clone();
            changed.as_object_mut().unwrap().remove(field);
            assert!(
                require_verified_safety(&changed, &target, file, "SQL01").is_err(),
                "{field}"
            );
        }
        let mut changed = target.clone();
        changed.created = "recreated after review".into();
        assert!(require_verified_safety(&good, &changed, file, "SQL01").is_err());
        let mut changed = good.clone();
        changed["verified"] = json!(false);
        assert!(require_verified_safety(&changed, &target, file, "SQL01").is_err());
        assert!(require_verified_safety(&good, &target, "B:\\other.bak", "SQL01").is_err());
    }
    #[test]
    fn output_parameters_use_safe_declared_sql_types() {
        assert_eq!(output_type(&json!({"type":"int"})).unwrap(), "int");
        assert_eq!(
            output_type(&json!({"type":"nvarchar"})).unwrap(),
            "nvarchar(max)"
        );
        assert!(output_type(&json!({"type":"dbo.CustomType"})).is_err());
        assert!(output_type(&json!({"type":"int; DROP DATABASE x"})).is_err());
    }
    #[test]
    fn existing_layout_refuses_mismatched_file_counts_and_file_types() {
        let target = target();
        let plan = SqlRestorePlan {
            target_database: target.name.clone(),
            overwrite: true,
            recovery: RestoreRecovery::Full,
            placement: RestorePlacement::Existing,
            safety_directory: Some("B:\\Backups".into()),
            post_action: RestorePostAction::None,
            failure: RestoreFailure::Revert,
        };
        let file = SqlBackupFile {
            logical: "data".into(),
            physical: "C:\\x.mdf".into(),
            is_log: false,
        };
        assert!(placement(
            &plan,
            std::slice::from_ref(&file),
            Some(&target),
            &json!({})
        )
        .is_err());
        assert!(placement(&plan, &[file.clone(), file], Some(&target), &json!({})).is_err());
        assert!(placement(&plan, &[], None, &json!({})).is_err());
    }
    fn target() -> Database {
        Database {
            id: 7,
            name: "Target".into(),
            created: "fixture".into(),
            state: "ONLINE".into(),
            recovery: "FULL".into(),
            access: "MULTI_USER".into(),
            ag: false,
            files: vec![
                File {
                    id: 1,
                    logical: "old_data".into(),
                    physical: "D:\\SQL\\Target.mdf".into(),
                    is_log: false,
                },
                File {
                    id: 2,
                    logical: "old_log".into(),
                    physical: "L:\\SQL\\Target.ldf".into(),
                    is_log: true,
                },
            ],
        }
    }
    #[test]
    fn placement_preserves_existing_paths_and_escapes_recovery_commands() {
        let target = target();
        let plan = SqlRestorePlan {
            target_database: target.name.clone(),
            overwrite: true,
            recovery: RestoreRecovery::Full,
            placement: RestorePlacement::Existing,
            safety_directory: Some("B:\\Backups".into()),
            post_action: RestorePostAction::None,
            failure: RestoreFailure::Revert,
        };
        let files = vec![
            SqlBackupFile {
                logical: "source".into(),
                physical: "C:\\source.mdf".into(),
                is_log: false,
            },
            SqlBackupFile {
                logical: "source_log".into(),
                physical: "C:\\source.ldf".into(),
                is_log: true,
            },
        ];
        let result = placement(&plan, &files, Some(&target), &json!({})).unwrap();
        assert_eq!(result[0].logical, "source");
        assert_eq!(result[0].physical, "D:\\SQL\\Target.mdf");
        assert_eq!(result[1].physical, "L:\\SQL\\Target.ldf");
        assert!(restore_preimage_sql(&target, "B:\\it'works.bak").contains("it''works.bak"));
    }
    #[test]
    fn path_checks_reject_traversal_and_non_server_paths() {
        for path in ["C:\\SQL", "D:/Data"] {
            assert!(local_path(path).is_ok());
        }
        for path in [
            "relative",
            "\\\\host\\share",
            "C:\\SQL\\..\\Windows",
            "C:\\SQL:stream",
            "C:\\SQL\\bad*",
        ] {
            assert!(local_path(path).is_err(), "{path}");
        }
    }
}
