use std::sync::atomic::{AtomicBool, Ordering};
static RESTARTING: AtomicBool = AtomicBool::new(false);
pub fn restarting() -> bool {
    RESTARTING.load(Ordering::SeqCst)
}
pub fn status() -> serde_json::Value {
    let mut view = pbsgui_core::engine_control::status();
    view["restarting"] = restarting().into();
    if let Ok(bytes) = std::fs::read(crate::config::config_dir().join("engine-restart-status.json"))
    {
        if bytes.len() < 65536 {
            if let Ok(value) = crate::signed::deserialize::<serde_json::Value>(&bytes) {
                view["last_restart"] = value;
            }
        }
    }
    view
}
pub async fn restart(confirmed: bool) -> anyhow::Result<serde_json::Value> {
    anyhow::ensure!(
        confirmed,
        "Confirm that restarting the engine will reconnect the web interface"
    );
    let _activity = crate::updates::ACTIVITY.try_write().map_err(|_| {
        anyhow::anyhow!("Backups or other operations are active. Cancel running jobs and retry.")
    })?;
    anyhow::ensure!(
        !crate::updates::installing(),
        "Update installation is in progress"
    );
    anyhow::ensure!(
        status()["can_restart"] == true,
        "Engine service is unavailable or belongs to another installation"
    );
    anyhow::ensure!(
        !RESTARTING.swap(true, Ordering::SeqCst),
        "Engine restart already requested"
    );
    let result = (|| -> anyhow::Result<tokio::process::Child> {
        let helper = std::env::current_exe()?.with_file_name("pbsgui-config.exe");
        anyhow::ensure!(
            helper.is_file(),
            "pbsgui-config.exe must be installed beside the engine"
        );
        let mut command = tokio::process::Command::new(helper);
        command.args([
            "restart-engine",
            "--yes",
            "--expected-engine-pid",
            &std::process::id().to_string(),
        ]);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        Ok(command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(false)
            .spawn()?)
    })();
    match result {
        Ok(mut child) => {
            tokio::spawn(async move {
                let _ = child.wait().await;
                RESTARTING.store(false, Ordering::SeqCst);
            });
            Ok(
                serde_json::json!({"restarting":true,"message":"Engine restart requested. The web service will reconnect; sign in again if prompted. Staged SQL files are retained."}),
            )
        }
        Err(e) => {
            RESTARTING.store(false, Ordering::SeqCst);
            Err(e)
        }
    }
}
