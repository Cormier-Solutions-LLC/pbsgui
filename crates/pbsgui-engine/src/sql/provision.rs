//! Shared provisioning used by explicit browser credentials and invoking-user helpers.
use super::probe::{connect_route, SqlClient};
use anyhow::{ensure, Context};
use pbsgui_ipc::{SqlAuth, SqlConnection, SqlProvisionPlan, SqlReplica, SqlTemporaryCredentials};
use serde_json::{json, Value};
const CERT: &str = "PBSGui_Backup_Metadata_v12";
const CERT_LOGIN: &str = "PBSGui_Backup_Metadata_v12_Login";
pub const STATE: &str = include_str!("metadata-state.sql");
pub const META: &str = include_str!("metadata-backup.sql");
pub const TOPOLOGY: &str = include_str!("metadata-topology.sql");
pub fn ident(value: &str) -> String {
    format!("[{}]", value.replace(']', "]]"))
}
pub fn literal(value: &str) -> String {
    format!("N'{}'", value.replace('\'', "''"))
}
fn generated_password() -> String {
    // Retain 256 random bits and guarantee all four password complexity classes.
    format!("Q9!m{}", pbsgui_core::accounts::random_secret())
}
fn normalized(server: &str) -> (String, String) {
    let (host, instance) = server.split_once('\\').unwrap_or((server, ""));
    let instance = if instance.eq_ignore_ascii_case("MSSQLSERVER") {
        ""
    } else {
        instance
    };
    (
        host.trim_end_matches('.').to_ascii_lowercase(),
        instance.to_ascii_lowercase(),
    )
}
pub fn same_server(left: &str, right: &str) -> bool {
    let (left, li) = normalized(left);
    let (right, ri) = normalized(right);
    li == ri
        && (left == right
            || ((!left.contains('.') || !right.contains('.'))
                && left.split('.').next() == right.split('.').next()))
}
pub fn targets(plan: &SqlProvisionPlan) -> Vec<SqlReplica> {
    let mut out = vec![SqlReplica {
        server: plan.connection.server.clone(),
        relay_agent: plan.connection.relay_agent.clone(),
        port: plan.connection.port,
        trust_server_certificate: plan.connection.trust_server_certificate.clone(),
    }];
    for replica in &plan.connection.replicas {
        if !out.iter().any(|r| same_server(&r.server, &replica.server)) {
            out.push(replica.clone());
        }
    }
    out
}
fn validate(plan: &SqlProvisionPlan) -> anyhow::Result<()> {
    ensure!(plan.databases.len() <= 256, "Select one or more databases");
    ensure!(
        !plan.repair_metadata || !plan.view_server_state,
        "VIEW SERVER STATE can be granted only during backup login creation"
    );
    ensure!(
        plan.login_name.encode_utf16().count() <= 128
            && !plan.login_name.trim().is_empty()
            && !plan.login_name.chars().any(char::is_control),
        "Enter a valid login name"
    );
    for db in &plan.databases {
        ensure!(
            db.encode_utf16().count() <= 128
                && !db.is_empty()
                && !db.chars().any(char::is_control)
                && !db.eq_ignore_ascii_case("tempdb"),
            "Invalid backup database"
        );
    }
    ensure!(targets(plan).len() <= 32, "Too many replica targets");
    Ok(())
}
fn has_staging_paths(plan: &SqlProvisionPlan) -> bool {
    plan.connection.staging.as_ref().is_some_and(|stage| {
        !stage.sql_path.trim().is_empty() && !stage.read_path.trim().is_empty()
    })
}
async fn login(
    connection: &SqlConnection,
    target: &SqlReplica,
    creds: &SqlTemporaryCredentials,
    invoker: bool,
) -> anyhow::Result<SqlClient> {
    ensure!(invoker||!matches!(creds.auth,SqlAuth::Integrated),"Browser/engine provisioning requires explicit temporary SQL or Windows credentials; integrated setup must run as the invoking desktop/CLI user");
    let agent = target
        .relay_agent
        .as_deref()
        .filter(|_| !connection.relay_direct);
    connect_route(
        &target.server,
        target.port,
        &creds.auth,
        creds.password.as_deref(),
        target.trust_server_certificate.as_ref(),
        agent,
        connection.relay_fallback_direct,
    )
    .await
    .map(|(client, _)| client)
    .map_err(|e| redact(e, creds.password.as_deref()))
}
pub(super) fn redact(error: anyhow::Error, secret: Option<&str>) -> anyhow::Error {
    let text = format!("{error:#}");
    anyhow::anyhow!(match secret.filter(|s| !s.is_empty()) {
        Some(s) => text.replace(s, "[redacted]"),
        None => text,
    })
}
async fn rows(client: &mut SqlClient, sql: String) -> anyhow::Result<Vec<tiberius::Row>> {
    Ok(client.simple_query(sql).await?.into_first_result().await?)
}
fn text(row: &tiberius::Row, column: &str) -> String {
    row.get::<&str, _>(column).unwrap_or_default().to_string()
}
pub async fn preview(
    plan: &SqlProvisionPlan,
    creds: &SqlTemporaryCredentials,
    invoker: bool,
) -> anyhow::Result<Value> {
    preview_inner(plan, creds, invoker).await.map_err(|e| {
        redact(
            redact(
                redact(e, creds.password.as_deref()),
                plan.sql_password.as_deref(),
            ),
            plan.windows_password.as_deref(),
        )
    })
}
async fn preview_inner(
    plan: &SqlProvisionPlan,
    creds: &SqlTemporaryCredentials,
    invoker: bool,
) -> anyhow::Result<Value> {
    validate(plan)?;
    let backup_name = plan.windows_account.as_deref().unwrap_or(&plan.login_name);
    let runtime_type = if plan.windows_account.is_some() {
        "U"
    } else {
        "S"
    };
    let mut views = Vec::new();
    let mut available = Vec::<String>::new();
    let mut discovered = Vec::<SqlReplica>::new();
    let known = targets(plan);
    let relay_agents = crate::relay::server::global()
        .map(|relay| relay.agents())
        .unwrap_or_default();
    for target in &known {
        let mut client = login(&plan.connection, target, creds, invoker)
            .await
            .with_context(|| {
                format!(
                    "{}:{}: verify setup credentials",
                    target.server,
                    target.port.unwrap_or(1433)
                )
            })?;
        let query=format!("SELECT SUSER_SNAME() AS identity_name,CAST(SERVERPROPERTY('ProductVersion') AS nvarchar(128)) AS product_version,CAST(SERVERPROPERTY('IsIntegratedSecurityOnly') AS int) AS windows_only,CAST(HAS_PERMS_BY_NAME(NULL,NULL,'CONTROL SERVER') AS int) AS can_provision,CAST(CASE WHEN SUSER_ID({}) IS NULL THEN 0 ELSE 1 END AS int) AS login_exists",literal(plan.windows_account.as_deref().unwrap_or(&plan.login_name)));
        let row = rows(&mut client, query)
            .await?
            .into_iter()
            .next()
            .context("Instance identity unavailable")?;
        let identity = text(&row, "identity_name");
        if views.is_empty() {
            for db in rows(
                &mut client,
                "SELECT name FROM sys.databases WHERE database_id<>2 AND state=0 ORDER BY name"
                    .into(),
            )
            .await?
            {
                available.push(text(&db, "name"));
            }
        }
        let mixed = row.get::<i32, _>("windows_only") == Some(0);
        let server_permission = row.get::<i32, _>("can_provision") == Some(1);
        let exists = row.get::<i32, _>("login_exists") == Some(1);
        let (login_type, login_sid, login_disabled) = if exists {
            let query = format!("SELECT CONVERT(nvarchar(2),type) AS login_type, CONVERT(nvarchar(172),sid,1) AS login_sid, CAST(is_disabled AS int) AS login_disabled FROM sys.server_principals WHERE name={}", literal(backup_name));
            match rows(&mut client, query).await?.into_iter().next() {
                Some(row) => (
                    text(&row, "login_type"),
                    text(&row, "login_sid"),
                    row.get::<i32, _>("login_disabled") != Some(0),
                ),
                None => (String::new(), String::new(), true),
            }
        } else {
            (String::new(), String::new(), false)
        };
        let can_reuse = plan.wizard_setup
            && login_type == runtime_type
            && !login_disabled
            && !identity.eq_ignore_ascii_case(backup_name)
            && (plan.windows_account.is_some()
                || plan
                    .sql_password
                    .as_ref()
                    .is_some_and(|value| !value.is_empty()));
        let mut dbs = Vec::new();
        for db in &plan.databases {
            let query=format!("SELECT CAST(HAS_PERMS_BY_NAME({db},'DATABASE','CONTROL') AS int) AS can_grant,CAST(DATABASEPROPERTYEX({db},'Updateability') AS nvarchar(128)) AS updateability,CAST(sys.fn_hadr_is_primary_replica({db}) AS int) AS is_primary, CAST(CASE WHEN DB_ID({db}) IS NULL THEN 0 ELSE 1 END AS int) AS present;",db=literal(db));
            let row = rows(&mut client, query)
                .await?
                .into_iter()
                .next()
                .context("Database permissions unavailable")?;
            let is_secondary = row.get::<i32, _>("is_primary") == Some(0);
            dbs.push(json!({"database":db,"can_grant":row.get::<i32,_>("can_grant")==Some(1),"writable":!is_secondary && text(&row,"updateability")=="READ_WRITE","is_secondary":is_secondary,"present":row.get::<i32,_>("present")==Some(1)}));
            let topology=format!("SELECT DISTINCT ar.replica_server_name FROM sys.databases d JOIN sys.availability_replicas local_replica ON local_replica.replica_id=d.replica_id JOIN sys.availability_replicas ar ON ar.group_id=local_replica.group_id WHERE d.name={}",literal(db));
            for row in rows(&mut client, topology).await? {
                let server = text(&row, "replica_server_name");
                if !server.is_empty() && !discovered.iter().any(|r| same_server(&r.server, &server))
                {
                    let saved = known
                        .iter()
                        .find(|r| same_server(&r.server, &server))
                        .cloned();
                    let host = server.split('\\').next().unwrap_or(&server);
                    let relay_agent = relay_agents
                        .iter()
                        .find(|agent| !agent.incompatible && same_server(host, &agent.host))
                        .map(|agent| agent.name.clone());
                    discovered.push(saved.unwrap_or(SqlReplica {
                        server,
                        relay_agent,
                        port: plan.connection.port,
                        trust_server_certificate: None,
                    }));
                }
            }
        }
        let service=rows(&mut client,"SELECT TOP 1 service_account FROM sys.dm_server_services WHERE servicename LIKE 'SQL Server (%'".into()).await.ok().and_then(|r|r.into_iter().next()).map(|r|text(&r,"service_account")).unwrap_or_default();
        views.push(json!({"server":target.server,"port":target.port.unwrap_or(1433),"identity":identity,"product_version":text(&row,"product_version"),"mixed_mode":mixed,"can_provision":server_permission,"login_exists":exists,"can_reuse_login":can_reuse,"login_sid":login_sid,"databases":dbs,"sql_service_identity":service}));
    }
    let missing: Vec<_> = discovered
        .iter()
        .filter(|r| !known.iter().any(|k| same_server(&r.server, &k.server)))
        .cloned()
        .collect();
    let mut clean = plan.clone();
    clean.windows_password = None;
    clean.sql_password = None;
    let token = pbsgui_core::accounts::digest(&serde_json::to_string(
        &json!({"plan":clean,"targets":views,"discovered":discovered}),
    )?);
    let databases_without_writable_primary: Vec<_> = plan
        .databases
        .iter()
        .filter(|database| {
            !views.iter().any(|v| {
                v["databases"].as_array().is_some_and(|dbs| {
                    dbs.iter().any(|d| {
                        d["database"].as_str() == Some(database.as_str()) && d["writable"] == true
                    })
                })
            })
        })
        .cloned()
        .collect();
    let sids: std::collections::HashSet<_> = views
        .iter()
        .filter_map(|v| v["login_sid"].as_str().filter(|sid| !sid.is_empty()))
        .collect();
    let conflicting_sids = sids.len() > 1;
    let credentials_ready = !conflicting_sids
        && views.iter().all(|v| {
            v["can_provision"] == true
                && (plan.repair_metadata
                    || ((v["login_exists"] == false || v["can_reuse_login"] == true)
                        && (plan.windows_account.is_some() || v["mixed_mode"] == true)
                        && v["databases"].as_array().is_some_and(|dbs| {
                            dbs.iter().all(|d| {
                                d["is_secondary"] == true
                                    || (d["writable"] == true && d["can_grant"] == true)
                            })
                        })))
        })
        && missing.is_empty()
        && (plan.repair_metadata || databases_without_writable_primary.is_empty())
        && (plan.repair_metadata || !plan.databases.is_empty());
    let can_apply =
        credentials_ready && (plan.wizard_setup || plan.repair_metadata || has_staging_paths(plan));
    Ok(
        json!({"available_databases":available,"engine_host":std::env::var("COMPUTERNAME").unwrap_or_default(),"identity":views.first().and_then(|v|v.get("identity")),"targets":views,"discovered_replicas":discovered,"unreviewed_replicas":missing,"databases_without_writable_primary":databases_without_writable_primary,"conflicting_sids":conflicting_sids,"credentials_ready":credentials_ready,"can_apply":can_apply,"preview_token":token,"login_name":plan.windows_account.as_deref().unwrap_or(&plan.login_name),"databases":plan.databases,"log_backups":plan.log_backups,"sql_preview":grant_preview(plan),"instructions":"Review all discovered replica ports and certificates, then preview again. CONTROL SERVER is required on each instance; selected-database CONTROL is required only on writable primaries. AG secondaries receive database users and grants through replication. Every selected database needs an approved writable primary. A wizard can update grants for a verified dedicated backup login. Existing passwords are preserved. Windows-only instances require an existing dedicated Windows identity or manual setup; mixed mode is never changed."}),
    )
}
pub fn grant_preview(plan: &SqlProvisionPlan) -> String {
    if plan.repair_metadata {
        return "Repair immutable certificate-signed metadata helpers on all reviewed instances. Grant VIEW SERVER STATE and VIEW ANY DEFINITION only to the metadata certificate principal (plus VIEW SERVER PERFORMANCE STATE on SQL Server 2022+). No runtime login, user, password or saved connection is changed.".into();
    }
    let login = plan.windows_account.as_deref().unwrap_or(&plan.login_name);
    let mut out=match &plan.windows_account{Some(_)=>format!("CREATE LOGIN {} FROM WINDOWS;\n",ident(login)),None=>format!("CREATE LOGIN {} WITH PASSWORD = N'<generated securely at apply>', SID = <same generated SID on all replicas>, CHECK_POLICY = ON, CHECK_EXPIRATION = OFF;\n",ident(login))};
    if plan.wizard_setup {
        out.insert_str(0, "-- Create the login when missing; verify an existing dedicated login before extending its grants.
");
    }
    out.push_str("-- Install immutable certificate-signed master metadata procedures and grant runtime EXECUTE on them.\n");
    if let Some(grant) = view_server_state_grant(plan, login) {
        out.push_str(&grant);
        out.push('\n');
    }
    for db in &plan.databases {
        if db.eq_ignore_ascii_case("master") {
            out.push_str(&format!("USE master; GRANT CONNECT,BACKUP DATABASE{} TO {}; -- Retain bounded helper EXECUTE rights.\n",if plan.log_backups{",BACKUP LOG"}else{""},ident(login)));
            continue;
        }
        out.push_str(&format!("-- Run database grants only on its writable primary; AG replication carries the user/SID.\nUSE {};\nCREATE USER {} FOR LOGIN {};\nGRANT CONNECT, BACKUP DATABASE{} TO {};\nDENY SELECT, INSERT, UPDATE, DELETE, EXECUTE TO {};\n",ident(db),ident(login),ident(login),if plan.log_backups{", BACKUP LOG"}else{""},ident(login),ident(login)));
    }
    out
}
fn view_server_state_grant(plan: &SqlProvisionPlan, login: &str) -> Option<String> {
    plan.view_server_state
        .then(|| format!("GRANT VIEW SERVER STATE TO {};", ident(login)))
}
async fn install_metadata(client: &mut SqlClient) -> anyhow::Result<()> {
    let password = generated_password();
    let sql=format!("USE master; IF CERT_ID({cert}) IS NULL CREATE CERTIFICATE {ci} ENCRYPTION BY PASSWORD={pw} WITH SUBJECT=N'PBSGui bounded backup metadata'; IF SUSER_ID({login}) IS NULL CREATE LOGIN {li} FROM CERTIFICATE {ci}; IF NOT EXISTS(SELECT 1 FROM sys.server_principals WHERE name={login} AND type='C') THROW 51010,'Metadata principal name is already in use',1; GRANT VIEW SERVER STATE, VIEW ANY DEFINITION TO {li}; IF TRY_CONVERT(int,SERVERPROPERTY('ProductMajorVersion'))>=16 EXEC(N'GRANT VIEW SERVER PERFORMANCE STATE TO {li}'); DECLARE @binary nvarchar(max)=CONVERT(nvarchar(max),CERTENCODED(CERT_ID({cert})),1); IF NOT EXISTS(SELECT 1 FROM msdb.sys.certificates WHERE name={cert}) EXEC(N'USE msdb; CREATE CERTIFICATE {ci} FROM BINARY = '+@binary); IF (SELECT thumbprint FROM master.sys.certificates WHERE name={cert})<>(SELECT thumbprint FROM msdb.sys.certificates WHERE name={cert}) THROW 51011,'Metadata certificate mismatch',1; EXEC(N'USE msdb; IF USER_ID({quoted_cert}) IS NULL CREATE USER {ci} FROM CERTIFICATE {ci}; GRANT SELECT ON dbo.backupset TO {ci}; GRANT SELECT ON dbo.backupmediafamily TO {ci}; GRANT SELECT ON dbo.backupfile TO {ci};');",cert=literal(CERT),ci=ident(CERT),pw=literal(&password),login=literal(CERT_LOGIN),li=ident(CERT_LOGIN),quoted_cert=literal(CERT).replace('\'',"''"));
    client.simple_query(sql).await?.into_results().await?;
    for (name, module) in [
        ("pbsgui_v12_state", STATE),
        ("pbsgui_v12_backup", META),
        ("pbsgui_v12_topology", TOPOLOGY),
    ] {
        let sql=format!("USE master; DECLARE @module nvarchar(max)={module}; IF OBJECT_ID({object},N'P') IS NULL EXEC(@module); ELSE IF REPLACE(OBJECT_DEFINITION(OBJECT_ID({object})),NCHAR(13)+NCHAR(10),NCHAR(10)) COLLATE Latin1_General_100_BIN2<>@module COLLATE Latin1_General_100_BIN2 THROW 51012,'An existing metadata procedure differs; review it rather than overwriting',1; IF NOT EXISTS(SELECT 1 FROM sys.crypt_properties cp JOIN sys.certificates c ON c.thumbprint=cp.thumbprint WHERE cp.major_id=OBJECT_ID({object}) AND c.name={cert}) ADD SIGNATURE TO OBJECT::dbo.{proc} BY CERTIFICATE {ci} WITH PASSWORD={pw};",module=literal(module.replace("\r\n","\n").trim_end()),object=literal(&format!("dbo.{name}")),proc=ident(name),cert=literal(CERT),ci=ident(CERT),pw=literal(&password));
        client.simple_query(sql).await?.into_results().await?;
    }
    Ok(())
}
pub struct Applied {
    pub connection: SqlConnection,
    pub password: Option<String>,
    pub message: String,
}
/// Read exact SQL history for retained operations without running any new backup.
pub async fn refresh_saved_pending(
    connection_id: &str,
    provision: Option<SqlTemporaryCredentials>,
) -> anyhow::Result<pbsgui_ipc::Reply> {
    let mut connection = crate::connstore::sql_connections()
        .get(connection_id)
        .context("SQL connection not found")?;
    let password = match provision {
        Some(creds) => {
            ensure!(
                !matches!(creds.auth, SqlAuth::Integrated),
                "Choose explicit one-time SQL or Windows credentials"
            );
            connection.auth = creds.auth;
            creds.password
        }
        None => crate::secrets::get(&crate::connstore::sql_secret_key(connection_id))?,
    };
    let (success, message) =
        super::native::refresh_pending_metadata(&connection, password.as_deref())
            .await
            .map_err(|error| redact(error, password.as_deref()))?;
    Ok(pbsgui_ipc::Reply::Finished { success, message })
}
/// Repair only the approved saved endpoints; temporary credentials never enter a store.
pub async fn repair_saved(
    connection_id: &str,
    provision: Option<SqlTemporaryCredentials>,
    token: Option<&str>,
    confirmed: bool,
) -> anyhow::Result<pbsgui_ipc::Reply> {
    let connection = crate::connstore::sql_connections()
        .get(connection_id)
        .context("SQL connection not found")?;
    let saved = provision.is_none();
    let creds = match provision {
        Some(creds) => creds,
        None => SqlTemporaryCredentials {
            auth: connection.auth.clone(),
            password: crate::secrets::get(&crate::connstore::sql_secret_key(connection_id))?,
        },
    };
    let plan = saved_repair_plan(connection);
    if confirmed {
        repair_metadata(
            &plan,
            &creds,
            token.context("Preview metadata repair before applying")?,
            true,
            saved,
        )
        .await
    } else {
        let view = preview(&plan, &creds, saved).await?;
        Ok(pbsgui_ipc::Reply::SqlProvisionPreview { view })
    }
}
fn saved_repair_plan(connection: SqlConnection) -> SqlProvisionPlan {
    // Database grants and account changes are never part of this operation.
    SqlProvisionPlan {
        wizard_setup: false,
        sql_password: None,
        connection,
        repair_metadata: true,
        login_name: "existing-backup-account".into(),
        windows_account: None,
        windows_password: None,
        windows_integrated: false,
        databases: vec![],
        log_backups: false,
        view_server_state: false,
    }
}
pub async fn repair_metadata(
    plan: &SqlProvisionPlan,
    creds: &SqlTemporaryCredentials,
    token: &str,
    confirmed: bool,
    invoker: bool,
) -> anyhow::Result<pbsgui_ipc::Reply> {
    ensure!(
        plan.repair_metadata && confirmed,
        "Preview and confirm metadata helper repair"
    );
    let view = preview(plan, creds, invoker).await?;
    ensure!(
        view["preview_token"].as_str() == Some(token) && view["can_apply"] == true,
        "Provisioning state changed or repair is blocked; preview again"
    );
    for target in targets(plan) {
        let operation = async {
            let mut client = login(&plan.connection, &target, creds, invoker).await?;
            install_metadata(&mut client).await
        }
        .await;
        operation
            .map_err(|e| redact(e, creds.password.as_deref()))
            .with_context(|| format!("Metadata helper repair stopped on {}", target.server))?;
    }
    Ok(pbsgui_ipc::Reply::Finished { success: true, message: "SQL metadata helpers repaired on all reviewed instances. Existing backup logins, users, passwords and connection settings were preserved. Retry backup readiness.".into() })
}
pub async fn apply(
    plan: &SqlProvisionPlan,
    creds: &SqlTemporaryCredentials,
    token: &str,
    confirmed: bool,
    invoker: bool,
) -> anyhow::Result<Applied> {
    ensure!(!plan.repair_metadata, "Use the metadata repair operation");
    ensure!(!plan.windows_integrated,"Supply a dedicated Windows runtime account and its password. Service/computer-identity mapping requires the offline manual instructions, with a review of existing service-account privileges.");
    ensure!(
        confirmed,
        "Preview and explicitly confirm the credential changes before applying"
    );
    ensure!(
        plan.wizard_setup || has_staging_paths(plan),
        "Both SQL-visible staging and engine-readable staging paths are required"
    );
    let view = preview(plan, creds, invoker).await?;
    ensure!(
        view["preview_token"].as_str() == Some(token),
        "Provisioning state changed; preview again before applying"
    );
    ensure!(view["can_apply"]==true,"Provisioning is not ready. Review permissions, existing-login conflicts, mixed mode, replica ports and certificate acceptance");
    if plan.windows_account.is_some() {
        ensure!(plan.windows_integrated||plan.windows_password.as_ref().is_some_and(|p|!p.is_empty()),"Enter the dedicated Windows runtime account password, or explicitly choose the engine service identity. No domain account is created.");
    }
    let password = if plan.windows_account.is_some() {
        plan.windows_password.clone()
    } else {
        Some(
            plan.sql_password
                .clone()
                .filter(|p| !p.is_empty())
                .unwrap_or_else(generated_password),
        )
    };
    let saved_sid = view["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|row| row["login_sid"].as_str().filter(|sid| !sid.is_empty()));
    let sid = if let Some(sid) =
        saved_sid.filter(|_| plan.windows_account.is_none() && plan.wizard_setup)
    {
        ensure!(
            sid.len() == 34
                && sid.starts_with("0x")
                && sid[2..].bytes().all(|b| b.is_ascii_hexdigit()),
            "Existing SQL backup login has an unsupported SID"
        );
        sid.to_owned()
    } else {
        format!("0x{}", uuid::Uuid::new_v4().simple())
    };
    let login_name = plan.windows_account.as_deref().unwrap_or(&plan.login_name);
    let runtime = SqlTemporaryCredentials {
        auth: match &plan.windows_account {
            Some(username) => SqlAuth::WindowsAccount {
                username: username.clone(),
            },
            None => SqlAuth::SqlLogin {
                username: login_name.into(),
            },
        },
        password: password.clone(),
    };
    if plan.wizard_setup {
        for (target, inspected) in targets(plan)
            .iter()
            .zip(view["targets"].as_array().unwrap())
        {
            if inspected["login_exists"] == true {
                let mut client = login(&plan.connection, target, &runtime, invoker)
                    .await
                    .with_context(|| {
                        format!(
                            "{}: verify the existing backup login and password",
                            target.server
                        )
                    })?;
                require_scoped_login(&mut client)
                    .await
                    .with_context(|| target.server.clone())?;
            }
        }
    }
    let mut completed = Vec::new();
    for (target, inspected) in targets(plan)
        .into_iter()
        .zip(view["targets"].as_array().unwrap())
    {
        let operation = async {
            let mut client = login(&plan.connection, &target, creds, invoker).await?;
            install_metadata(&mut client).await?;
            let name = literal(login_name);
            let user = ident(login_name);
            let login = if inspected["login_exists"] == true {
                let sid = literal(inspected["login_sid"].as_str().context("Login SID is unavailable")?);
                format!("IF NOT EXISTS (SELECT 1 FROM sys.server_principals WHERE name={name} AND CONVERT(nvarchar(172),sid,1)={sid} AND is_disabled=0) THROW 51020,'Backup login changed after preview',1;")
            } else {
                let create = match &plan.windows_account {
                    Some(_) => format!("CREATE LOGIN {user} FROM WINDOWS;"),
                    None => format!("CREATE LOGIN {user} WITH PASSWORD={},SID={sid},CHECK_POLICY=ON,CHECK_EXPIRATION=OFF;", literal(password.as_deref().unwrap_or_default())),
                };
                format!("IF SUSER_ID({name}) IS NOT NULL THROW 51020,'Login appeared after preview',1; {create}")
            };
            let master = ensure_user(login_name, plan.wizard_setup);
            let mut sql = format!("USE master; SET XACT_ABORT ON; BEGIN TRANSACTION; {login} {master} GRANT EXECUTE ON dbo.pbsgui_v12_state TO {user}; GRANT EXECUTE ON dbo.pbsgui_v12_backup TO {user}; GRANT EXECUTE ON dbo.pbsgui_v12_topology TO {user};");
            if let Some(grant) = view_server_state_grant(plan, login_name) {
                sql.push_str(&grant);
            }
            let grants = if plan.log_backups { "CONNECT,BACKUP DATABASE,BACKUP LOG" } else { "CONNECT,BACKUP DATABASE" };
            for db in &plan.databases {
                if db.eq_ignore_ascii_case("master") {
                    sql.push_str(&format!(" GRANT {grants} TO {user};"));
                    continue;
                }
                let create = ensure_user(login_name, plan.wizard_setup);
                let inner = literal(&format!("USE {}; {create} GRANT {grants} TO {user};", ident(db)));
                sql.push_str(&format!(" IF DATABASEPROPERTYEX({},'Updateability')='READ_WRITE' AND ISNULL(sys.fn_hadr_is_primary_replica({}),1)=1 BEGIN EXEC({inner}); END;", literal(db), literal(db)));
            }
            sql.push_str(" COMMIT TRANSACTION;");
            client.simple_query(sql).await?.into_results().await?;
            Ok::<_, anyhow::Error>(())
        }.await;
        if let Err(error) = operation {
            let error = redact(
                redact(error, creds.password.as_deref()),
                password.as_deref(),
            );
            anyhow::bail!("Provisioning stopped on {}: {}. Already completed instances: {}. No existing password was reset. Review/remove only the newly created unused database users and login on those instances before retrying with this name; metadata helper installation is retained. Do not remove accounts used by existing jobs.",target.server,error,completed.join(", "));
        }
        completed.push(target.server);
    }
    let mut connection = plan.connection.clone();
    connection.auth = runtime.auth;
    connection.credential_warning = false;
    if let Some(stage) = connection.staging.as_mut() {
        stage.databases.clone_from(&plan.databases);
        stage.log_backups = plan.log_backups;
    }
    if plan.wizard_setup {
        let checks = runtime_checks(
            &connection,
            password.as_deref(),
            &plan.databases,
            plan.log_backups,
        )
        .await;
        let failures: Vec<_> = checks
            .iter()
            .filter(|check| check["status"] == "fail")
            .collect();
        ensure!(
            failures.is_empty(),
            "SQL changes completed, but backup login verification failed. {}",
            failures
                .iter()
                .map(|check| format!(
                    "{}: {}",
                    check["host"].as_str().unwrap_or_default(),
                    check["detail"].as_str().unwrap_or_default()
                ))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    Ok(Applied {
        connection,
        password,
        message: format!(
            "Backup login and grants confirmed on {}.",
            completed.join(", ")
        ),
    })
}
fn ensure_user(login: &str, reuse: bool) -> String {
    let name = literal(login);
    let user = ident(login);
    let on_existing = if reuse {
        format!("IF NOT EXISTS (SELECT 1 FROM sys.database_principals WHERE name={name} AND sid=SUSER_SID({name})) THROW 51021,'Existing database user is mapped to another login',1;")
    } else {
        "THROW 51021,'Database user already exists',1;".into()
    };
    let restrict = "IF DB_NAME() <> N'master' DENY SELECT,INSERT,UPDATE,DELETE,EXECUTE";
    format!("IF USER_ID({name}) IS NULL BEGIN CREATE USER {user} FOR LOGIN {user}; {restrict} TO {user}; END ELSE BEGIN {on_existing} END;")
}

async fn require_scoped_login(client: &mut SqlClient) -> anyhow::Result<()> {
    let row = rows(client, "SELECT CAST(IS_SRVROLEMEMBER('sysadmin') AS int) AS sysadmin, CAST(HAS_PERMS_BY_NAME(NULL,NULL,'CONTROL SERVER') AS int) AS control".into())
        .await?.into_iter().next().context("Backup login permissions are unavailable")?;
    ensure!(
        row.get::<i32, _>("sysadmin") == Some(0) && row.get::<i32, _>("control") == Some(0),
        "Choose a dedicated backup login without sysadmin or CONTROL SERVER"
    );
    Ok(())
}

fn check(section: &str, host: &str, label: &str, status: &str, detail: impl AsRef<str>) -> Value {
    json!({"section": section, "host": host, "label": label, "status": status, "detail": detail.as_ref()})
}

async fn runtime_checks(
    connection: &SqlConnection,
    password: Option<&str>,
    databases: &[String],
    log_backups: bool,
) -> Vec<Value> {
    let plan = saved_repair_plan(connection.clone());
    let mut checks = Vec::new();
    let mut writable = std::collections::HashSet::new();
    for target in targets(&plan) {
        let host = format!("{}:{}", target.server, target.port.unwrap_or(1433));
        let attempt = super::probe::connect_target_route(connection, &target, password).await;
        let mut client = match attempt {
            Ok((client, relayed)) => {
                checks.push(check(
                    "endpoints",
                    &host,
                    "SQL connection",
                    "ok",
                    if relayed {
                        "Connected and authenticated through the SQL-host relay."
                    } else {
                        "Connected and authenticated directly."
                    },
                ));
                client
            }
            Err(error) => {
                checks.push(check(
                    "endpoints",
                    &host,
                    "SQL connection",
                    "fail",
                    redact(error, password).to_string(),
                ));
                continue;
            }
        };
        let account = async {
            require_scoped_login(&mut client).await?;
            let row = rows(&mut client, "USE master; SELECT CAST(HAS_PERMS_BY_NAME('dbo.pbsgui_v12_state','OBJECT','EXECUTE') AS int) AS state_ok, CAST(HAS_PERMS_BY_NAME('dbo.pbsgui_v12_backup','OBJECT','EXECUTE') AS int) AS backup_ok, CAST(HAS_PERMS_BY_NAME('dbo.pbsgui_v12_topology','OBJECT','EXECUTE') AS int) AS topology_ok".into()).await?.into_iter().next().context("SQL metadata permissions unavailable")?;
            ensure!(["state_ok", "backup_ok", "topology_ok"].iter().all(|column| row.get::<i32, _>(*column) == Some(1)), "Backup login cannot execute the SQL metadata helpers");
            Ok::<(), anyhow::Error>(())
        }.await;
        checks.push(match account {
            Ok(()) => check(
                "login",
                &host,
                "Dedicated backup login",
                "ok",
                "Scoped login and SQL metadata permissions verified.",
            ),
            Err(error) => check(
                "login",
                &host,
                "Dedicated backup login",
                "fail",
                redact(error, password).to_string(),
            ),
        });
        for db in databases {
            let result = async {
                let query = format!("SELECT DB_ID({}) AS database_id", literal(db));
                let row = rows(&mut client, query).await?.into_iter().next().context("Could not identify the selected database")?;
                if row.get::<i32, _>("database_id").is_none() { return Ok("Database is not present or visible on this replica."); }
                let state = super::native::state(&mut client, db).await?;
                if state.role == super::plan::Role::Secondary { return Ok("Availability Group secondary. The writable primary supplies the grant check."); }
                ensure!(!state.read_only, "Database is read-only");
                let query = format!("USE {}; SELECT CAST(HAS_PERMS_BY_NAME(DB_NAME(),'DATABASE','BACKUP DATABASE') AS int) AS can_backup, CAST(HAS_PERMS_BY_NAME(DB_NAME(),'DATABASE','BACKUP LOG') AS int) AS can_log, CAST(IS_MEMBER('db_owner') AS int) AS owner_role, CAST(HAS_PERMS_BY_NAME(DB_NAME(),'DATABASE','CONTROL') AS int) AS control_db, CAST(DATABASEPROPERTYEX(DB_NAME(),'Recovery') AS nvarchar(128)) AS recovery", ident(db));
                let row = rows(&mut client, query).await?.into_iter().next().context("Database backup rights are unavailable")?;
                ensure!(row.get::<i32, _>("owner_role") == Some(0) && row.get::<i32, _>("control_db") == Some(0), "Backup login has database owner or CONTROL permissions");
                ensure!(row.get::<i32, _>("can_backup") == Some(1), "Missing BACKUP DATABASE");
                ensure!(!log_backups || row.get::<i32, _>("can_log") == Some(1), "Missing BACKUP LOG");
                ensure!(!log_backups || text(&row, "recovery") != "SIMPLE", "Transaction-log backups need FULL or BULK_LOGGED recovery");
                Ok::<&str, anyhow::Error>("")
            }.await;
            match result {
                Ok("") => {
                    writable.insert(db);
                    checks.push(check("databases", &host, db, "ok", if log_backups {
                        "Full and log backup permissions and recovery model verified. A successful base full starts the recoverable chain."
                    } else { "Full backup permission verified." }));
                }
                Ok(reason) => checks.push(check("databases", &host, db, "skipped", reason)),
                Err(error) => checks.push(check(
                    "databases",
                    &host,
                    db,
                    "fail",
                    redact(error, password).to_string(),
                )),
            }
        }
    }
    for db in databases.iter().filter(|db| !writable.contains(db)) {
        checks.push(check(
            "databases",
            &connection.server,
            db,
            "fail",
            "No approved writable primary passed the backup checks.",
        ));
    }
    checks
}

pub async fn verify_setup(
    connection: &SqlConnection,
    password: Option<&str>,
    databases: &[String],
    log_backups: bool,
) -> Value {
    let mut checks = runtime_checks(connection, password, databases, log_backups).await;
    let engine_host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    let relay_primary = connection
        .relay_agent
        .as_deref()
        .filter(|_| !connection.relay_direct);
    if relay_primary.is_some() && connection.relay_fallback_direct {
        let mut direct = connection.clone();
        direct.relay_direct = true;
        checks.extend(
            runtime_checks(&direct, password, databases, log_backups)
                .await
                .into_iter()
                .map(|mut row| {
                    row["label"] = json!(format!(
                        "{} · direct fallback",
                        row["label"].as_str().unwrap_or("SQL check")
                    ));
                    row
                }),
        );
    }
    if let Some(stage) = &connection.staging {
        if let Some(agent) = relay_primary {
            let result = async {
                let relay =
                    crate::relay::server::global().context("Relay controller is unavailable")?;
                relay
                    .stage(
                        agent,
                        crate::relay::proto::StageAction::Prepare,
                        &format!("{}.bak", uuid::Uuid::new_v4()),
                    )
                    .await?;
                Ok::<(), anyhow::Error>(())
            }
            .await;
            let host = connection
                .server
                .split('\\')
                .next()
                .unwrap_or(&connection.server);
            let mut row = match result {
                Ok(()) => check(
                    "staging",
                    host,
                    "Relay staging",
                    "ok",
                    "Relay folder, write access and free space checks passed.",
                ),
                Err(error) => check(
                    "staging",
                    host,
                    "Relay staging",
                    "fail",
                    format!("{error:#}"),
                ),
            };
            row["relay_agent"] = json!(agent);
            checks.push(row);
        }
        if relay_primary.is_none() || connection.relay_fallback_direct {
            let local_sql = !engine_host.is_empty()
                && same_server(
                    connection.server.split('\\').next().unwrap_or_default(),
                    &engine_host,
                );
            let direct = if local_sql
                || stage.sql_path.starts_with("\\\\")
                || stage.sql_path.starts_with("//")
            {
                super::native::staging_preflight(stage).await
            } else {
                Err(anyhow::anyhow!("Direct backup to a remote SQL host needs a SQL-visible UNC staging path and a controller-readable folder"))
            };
            checks.push(match direct {
                Ok(_) => check("staging", &engine_host, "Direct staging", "ok", "Controller folder, ACL and free space checks passed. SQL service write access is exercised by the first backup."),
                Err(error) => check("staging", &engine_host, "Direct staging", "fail", format!("{error:#}")),
            });
        }
    } else {
        checks.push(check(
            "staging",
            &engine_host,
            "Staging",
            "fail",
            "Select SQL Staging and enter its paths.",
        ));
    }
    json!({"checks": checks})
}

impl Applied {
    pub fn into_wizard_reply(self) -> pbsgui_ipc::Reply {
        pbsgui_ipc::Reply::SqlProvisioned {
            connection: self.connection,
            message: self.message,
        }
    }
}
pub fn save_applied(applied: Applied) -> anyhow::Result<pbsgui_ipc::Reply> {
    let id = applied.connection.id.clone();
    if let Some(password) = &applied.password {
        crate::secrets::set(&crate::connstore::sql_secret_key(&id),password).context("SQL account was created, but its runtime secret could not be saved. The connection was not switched. Review the newly created unused login and remove it before re-running setup; do not reset/adopt existing logins.")?;
    }
    crate::connstore::sql_connections().save(applied.connection.clone()).context("SQL credentials were created and the runtime secret was stored, but the connection record could not be saved. Retry saving the connection with the same ID and a blank secret; do not recreate/reset the SQL login.")?;
    Ok(pbsgui_ipc::Reply::SqlProvisioned {
        connection: applied.connection,
        message: applied.message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_metadata_repair_needs_no_staging_or_new_account() {
        let connection:SqlConnection=serde_json::from_value(json!({"id":"saved","name":"VDI","server":"SQL01","auth":{"kind":"sql_login","username":"backup"},"backup_method":"vdi","failover_cluster":false,"replicas":[{"server":"SQL02","port":1433}]})).unwrap();
        let plan = saved_repair_plan(connection.clone());
        validate(&plan).unwrap();
        assert!(plan.repair_metadata);
        assert!(plan.databases.is_empty());
        assert_eq!(plan.connection, connection);
        assert_eq!(targets(&plan).len(), 2);
        let sql = grant_preview(&plan);
        assert!(!sql.contains("CREATE LOGIN"));
        assert!(!sql.contains("CREATE USER"));
        assert!(sql.contains("No runtime login"));
    }
    #[tokio::test]
    async fn credentials_can_be_reviewed_without_paths_but_creation_requires_staging() {
        let connection = serde_json::from_value(json!({
            "id":"new","name":"SQL","server":"SQL01","auth":{"kind":"integrated"},"backup_method":"vdi"
        })).unwrap();
        let mut plan = saved_repair_plan(connection);
        plan.repair_metadata = false;
        plan.login_name = "backup]login".into();
        plan.databases = vec!["Orders".into()];
        validate(&plan).unwrap();
        assert!(!grant_preview(&plan).contains("GRANT VIEW SERVER STATE"));
        plan.view_server_state = true;
        assert!(grant_preview(&plan).contains("GRANT VIEW SERVER STATE TO [backup]]login];"));
        let temporary = SqlTemporaryCredentials {
            auth: SqlAuth::Integrated,
            password: None,
        };
        let error = apply(&plan, &temporary, "not-reviewed", true, false)
            .await
            .err()
            .unwrap();
        assert!(error.to_string().contains("staging paths are required"));
    }
    #[test]
    fn reflected_temporary_credentials_are_redacted_from_errors() {
        let error = anyhow::anyhow!("SQL returned provision-secret and runtime-secret");
        let clean = redact(
            redact(error, Some("provision-secret")),
            Some("runtime-secret"),
        )
        .to_string();
        assert!(!clean.contains("provision-secret") && !clean.contains("runtime-secret"));
        assert!(clean.contains("[redacted]"));
    }
    #[test]
    fn endpoint_matching_preserves_domains_instances_and_default_aliases() {
        assert!(same_server("DB01", "db01.example.test"));
        assert!(same_server("DB01\\MSSQLSERVER", "db01.example.test."));
        assert!(!same_server("db01.first.test", "db01.second.test"));
        assert!(!same_server("DB01\\ONE", "DB01\\TWO"));
        assert_eq!(ident("name]quoted"), "[name]]quoted]");
        assert_eq!(literal("name'quoted"), "N'name''quoted'");
    }
}
