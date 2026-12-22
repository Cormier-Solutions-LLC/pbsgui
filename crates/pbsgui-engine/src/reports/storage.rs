//! Bounded, read-only capacity collection. Missing privileges stay explicit.
use anyhow::{ensure, Context};
use serde_json::{json, Value};
use std::{sync::OnceLock, time::Duration};
use tokio::sync::Mutex;
fn cache() -> &'static Mutex<Value> {
    static CACHE: OnceLock<Mutex<Value>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(json!({"rows":[],"generated_at":0,"loading":true})))
}
pub async fn view(store: std::sync::Arc<crate::jobstore::JobStore>) -> anyhow::Result<Value> {
    let Ok(mut result) = cache().try_lock() else {
        return Ok(
            json!({"rows":[],"loading":true,"message":"Storage collection is already in progress. Refresh shortly."}),
        );
    };
    let now = crate::config::unix_now();
    if now - result["generated_at"].as_i64().unwrap_or(0) < 60 {
        return Ok(result.clone());
    }
    let mut rows = Vec::new();
    let mut tasks = tokio::task::JoinSet::new();
    let limit = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
    tasks.spawn(async{static IO:OnceLock<std::sync::Arc<tokio::sync::Semaphore>>=OnceLock::new();let Ok(permit)=IO.get_or_init(||std::sync::Arc::new(tokio::sync::Semaphore::new(2))).clone().try_acquire_owned()else{return vec![json!({"source":"PBSGui volumes","status":"unavailable","error":"Local capacity collection is still busy"})];};match tokio::time::timeout(Duration::from_secs(5),tokio::task::spawn_blocking(move||{let _permit=permit;local()})).await {Ok(Ok(Ok(rows)))=>rows,other=>vec![json!({"source":"PBSGui volumes","status":"unavailable","error":format!("Local capacity collection did not complete: {other:?}")})]}});
    let sqls = crate::connstore::sql_connections().list();
    let servers = crate::connstore::pbs_servers().list();
    let mut skipped = sqls.len().saturating_sub(16) + servers.len().saturating_sub(16);
    for connection in sqls.into_iter().take(16) {
        let mut databases = connection
            .staging
            .as_ref()
            .map(|s| s.databases.clone())
            .unwrap_or_default();
        for job in store.list() {
            if let pbsgui_ipc::JobSource::Sql {
                connection_id,
                databases: scope,
                ..
            } = job.source
            {
                if connection_id == connection.id {
                    databases.extend(scope);
                }
            }
        }
        databases.sort();
        databases.dedup();
        let semaphore = limit.clone();
        tasks.spawn(async move {let _permit=semaphore.acquire().await.unwrap();let name=connection.name.clone();match tokio::time::timeout(Duration::from_secs(8),sql(connection,databases)).await{Ok(Ok(rows))=>rows,Ok(Err(error))=>vec![json!({"source":"SQL volumes","server":name,"status":"unavailable","error":format!("{error:#}. Capacity may require existing server metadata privileges. PBSGui does not grant extra privileges for reports.")})],Err(_)=>vec![json!({"source":"SQL volumes","server":name,"status":"unavailable","error":"Capacity query timed out"})]}});
    }
    for server in servers.into_iter().take(16) {
        let semaphore = limit.clone();
        tasks.spawn(async move{let _permit=semaphore.acquire().await.unwrap();let name=server.name.clone();match tokio::time::timeout(Duration::from_secs(8),pbs(server)).await{Ok(Ok(row))=>vec![row],Ok(Err(error))=>vec![json!({"source":"PBS datastore","server":name,"status":"unavailable","error":format!("{error:#}")})],Err(_)=>vec![json!({"source":"PBS datastore","server":name,"status":"unavailable","error":"Capacity query timed out"})]}});
    }
    let deadline = tokio::time::sleep(Duration::from_secs(18));
    tokio::pin!(deadline);
    loop {
        tokio::select! {item=tasks.join_next()=>match item {Some(Ok(mut data))=>rows.append(&mut data),Some(Err(error))=>rows.push(json!({"source":"Storage","status":"unavailable","error":error.to_string()})),None=>break},_=&mut deadline=>{skipped+=tasks.len();tasks.abort_all();break;}}
    }
    let retained = crate::sql::native::maintenance::inventory_report()
        .await
        .unwrap_or_else(|e| json!({"error":format!("{e:#}")}));
    *result = json!({"generated_at":now,"rows":rows,"retained":retained,"loading":false,"skipped":skipped,"coverage":"Capacity is sampled with saved credentials and approved endpoints. Unavailable data is not zero. Volumes can overlap SQL, engine and datastore views; these figures must not be added together. At most 16 SQL connections and 16 PBS servers are sampled per refresh."});
    Ok(result.clone())
}
async fn pbs(server: pbsgui_ipc::PbsServer) -> anyhow::Result<Value> {
    let repo: pbs_client::Repository = server.repository.parse()?;
    let secret = crate::secrets::get(&crate::connstore::pbs_secret_key(&server.id))?
        .context("Saved PBS credential unavailable")?;
    let client = pbs_client::ApiClient::from_repository(&repo, &secret, &server.fingerprint)?;
    let data = client.datastore_status(&repo.datastore).await?;
    let total = data["total"]
        .as_u64()
        .context("PBS did not expose total capacity")?;
    let free = data["avail"]
        .as_u64()
        .context("PBS did not expose free capacity")?;
    ensure!(free <= total, "PBS returned inconsistent capacity");
    Ok(
        json!({"source":"PBS datastore","server":server.name,"volume":repo.datastore,"total_bytes":total,"free_bytes":free,"used_bytes":data["used"].as_u64().unwrap_or(total-free),"status":"available"}),
    )
}
async fn sql(
    connection: pbsgui_ipc::SqlConnection,
    databases: Vec<String>,
) -> anyhow::Result<Vec<Value>> {
    let password = crate::secrets::get(&crate::connstore::sql_secret_key(&connection.id))?;
    let mut targets = connection.replicas.clone();
    targets.insert(
        0,
        pbsgui_ipc::SqlReplica {
            server: connection.server.clone(),
            port: connection.port,
            relay_agent: connection.relay_agent.clone(),
            trust_server_certificate: connection.trust_server_certificate.clone(),
        },
    );
    targets.dedup_by(|a, b| a.server.eq_ignore_ascii_case(&b.server) && a.port == b.port);
    if databases.is_empty() {
        return Ok(vec![
            json!({"source":"SQL volumes","server":connection.name,"status":"unavailable","error":"No approved backup database scope is configured for this connection"}),
        ]);
    }
    let mut rows = Vec::new();
    for target in targets.into_iter().take(8) {
        let sampled=async{let mut client=crate::sql::probe::connect(&target.server,target.port,&connection.auth,password.as_deref(),target.trust_server_certificate.as_ref()).await?;let names=databases.iter().take(128).map(|d|crate::sql::provision::literal(d)).collect::<Vec<_>>().join(",");let query=format!("SELECT v.volume_mount_point,v.logical_volume_name,v.file_system_type,MAX(v.total_bytes) AS total_bytes,MAX(v.available_bytes) AS free_bytes,SUM(CAST(f.size AS bigint)*8192) AS database_file_bytes FROM sys.master_files AS f CROSS APPLY sys.dm_os_volume_stats(f.database_id,f.file_id) AS v WHERE DB_NAME(f.database_id) IN ({names}) GROUP BY v.volume_mount_point,v.logical_volume_name,v.file_system_type");let data=client.simple_query(query).await?.into_first_result().await?;Ok::<_,anyhow::Error>(data.into_iter().map(|row|{let total=row.get::<i64,_>("total_bytes").and_then(|n|u64::try_from(n).ok());let free=row.get::<i64,_>("free_bytes").and_then(|n|u64::try_from(n).ok());json!({"source":"SQL volumes","server":target.server,"volume":row.get::<&str,_>("volume_mount_point").unwrap_or("Volume name not exposed"),"label":row.get::<&str,_>("logical_volume_name"),"filesystem":row.get::<&str,_>("file_system_type"),"total_bytes":total,"free_bytes":free,"used_bytes":total.zip(free).and_then(|(t,f)|t.checked_sub(f)),"database_file_bytes":row.get::<i64,_>("database_file_bytes"),"status":if total.is_some()&&free.is_some(){"available"}else{"unavailable"}})}).collect::<Vec<_>>())}.await;
        match sampled{Ok(mut data)=>rows.append(&mut data),Err(error)=>rows.push(json!({"source":"SQL volumes","server":target.server,"status":"unavailable","error":format!("{error:#}. Saved credentials may not have permission to read volume statistics.")}))};
    }
    Ok(rows)
}
#[cfg(windows)]
fn local() -> anyhow::Result<Vec<Value>> {
    use windows::{
        core::PCWSTR,
        Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
    };
    let drives = unsafe { GetLogicalDrives() };
    let mut rows = Vec::new();
    for number in 0..26 {
        if drives & (1 << number) == 0 {
            continue;
        }
        let volume = format!("{}:\\", (b'A' + number as u8) as char);
        let name = volume.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        if unsafe { GetDriveTypeW(PCWSTR(name.as_ptr())) } != 3 {
            continue;
        }
        let (mut available, mut total, mut free) = (0, 0, 0);
        match unsafe{GetDiskFreeSpaceExW(PCWSTR(name.as_ptr()),Some(&mut available),Some(&mut total),Some(&mut free))}{Ok(())=>rows.push(json!({"source":"PBSGui volumes","server":std::env::var("COMPUTERNAME").unwrap_or_default(),"volume":volume,"total_bytes":total,"free_bytes":free,"available_bytes":available,"used_bytes":total.saturating_sub(free),"status":"available"})),Err(error)=>rows.push(json!({"source":"PBSGui volumes","volume":volume,"status":"unavailable","error":error.to_string()}))}
    }
    Ok(rows)
}
#[cfg(not(windows))]
fn local() -> anyhow::Result<Vec<Value>> {
    let output = std::process::Command::new("df")
        .args(["-Pk", "-l"])
        .output()?;
    ensure!(output.status.success(), "df could not read local volumes");
    Ok(parse_df(&String::from_utf8_lossy(&output.stdout)))
}
#[cfg(any(test, not(windows)))]
fn parse_df(text: &str) -> Vec<Value> {
    text.lines().skip(1).filter_map(|line|{let fields=line.split_whitespace().collect::<Vec<_>>();if fields.len()<6{return None;}Some(json!({"source":"PBSGui volumes","volume":fields[5..].join(" "),"total_bytes":fields[1].parse::<u64>().ok()?.checked_mul(1024)?,"used_bytes":fields[2].parse::<u64>().ok()?.checked_mul(1024)?,"free_bytes":fields[3].parse::<u64>().ok()?.checked_mul(1024)?,"status":"available"}))}).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capacities_use_bytes_and_mounts_with_spaces() {
        let rows=parse_df("Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda 100 30 70 30% /mnt/local disk\n");
        assert_eq!(rows[0]["total_bytes"], 102400);
        assert_eq!(rows[0]["volume"], "/mnt/local disk");
    }
}
