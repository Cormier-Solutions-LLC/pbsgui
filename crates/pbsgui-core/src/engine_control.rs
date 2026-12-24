//! Local recovery control; does not depend on application sign-in or outbound TLS.
use serde_json::{json, Value};
pub fn status() -> Value {
    #[cfg(windows)]
    {
        match windows::open(false).and_then(|s| Ok(s.query_status()?)) {
            Ok(s) => {
                json!({"can_restart":true,"state":format!("{:?}",s.current_state),"pid":s.process_id})
            }
            Err(e) => json!({"can_restart":false,"message":format!("{e:#}")}),
        }
    }
    #[cfg(not(windows))]
    {
        json!({"can_restart":false,"message":"Engine service restart is available on Windows installations."})
    }
}
pub fn restart(expected_pid: Option<u32>) -> anyhow::Result<()> {
    crate::recovery::require_os_admin()?;
    #[cfg(windows)]
    {
        windows::restart(expected_pid)
    }
    #[cfg(not(windows))]
    {
        let _ = expected_pid;
        anyhow::bail!("Engine service restart is available on Windows installations")
    }
}
#[cfg(windows)]
mod windows {
    use std::time::{Duration, Instant};
    use windows_service::{
        service::{Service, ServiceAccess, ServiceState},
        service_manager::{ServiceManager, ServiceManagerAccess},
    };
    fn service(name: &str, binary: &str, mutate: bool) -> anyhow::Result<Service> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
        let access = ServiceAccess::QUERY_STATUS
            | ServiceAccess::QUERY_CONFIG
            | if mutate {
                ServiceAccess::STOP | ServiceAccess::START
            } else {
                ServiceAccess::empty()
            };
        let service = manager.open_service(name, access)?;
        let expected = std::env::current_exe()?.with_file_name(binary);
        let command = service
            .query_config()?
            .executable_path
            .to_string_lossy()
            .into_owned();
        let path = expected.to_string_lossy();
        anyhow::ensure!(
            command.eq_ignore_ascii_case(&format!("\"{path}\" service run"))
                || command.eq_ignore_ascii_case(&format!("{path} service run")),
            "{name} belongs to another installation; use its local service controls"
        );
        Ok(service)
    }
    pub fn open(mutate: bool) -> anyhow::Result<Service> {
        service("pbsgui-engine", "pbsgui-engine.exe", mutate)
    }
    fn wait(service: &Service, state: ServiceState) -> anyhow::Result<()> {
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            let actual = service.query_status()?;
            if actual.current_state == state {
                return Ok(());
            }
            anyhow::ensure!(
                Instant::now() < deadline,
                "Timed out waiting for service {state:?}"
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    pub fn restart(expected_pid: Option<u32>) -> anyhow::Result<()> {
        let engine = open(true)?;
        if let Some(pid) = expected_pid {
            anyhow::ensure!(
                engine.query_status()?.process_id == Some(pid),
                "Engine process changed; restart request was superseded"
            );
        }
        // Web depends on the engine. Restore its previous running state even if engine startup fails.
        let web = match service("pbsgui-web", "pbsgui-web.exe", true) {
            Ok(s) => Some(s),
            Err(e) => {
                let manager =
                    ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
                match manager.open_service("pbsgui-web", ServiceAccess::QUERY_STATUS) {
                    Err(windows_service::Error::Winapi(error))
                        if error.raw_os_error() == Some(1060) =>
                    {
                        None
                    }
                    _ => return Err(e),
                }
            }
        };
        let web_running = web
            .as_ref()
            .map(|s| {
                s.query_status()
                    .map(|s| s.current_state == ServiceState::Running)
            })
            .transpose()?
            .unwrap_or(false);
        if web_running {
            let s = web.as_ref().unwrap();
            s.stop()?;
            wait(s, ServiceState::Stopped)?;
        }
        let result = (|| -> anyhow::Result<()> {
            if engine.query_status()?.current_state != ServiceState::Stopped {
                engine.stop()?;
                wait(&engine, ServiceState::Stopped)?;
            }
            engine.start::<&str>(&[])?;
            wait(&engine, ServiceState::Running)?;
            if let Some(pid) = expected_pid {
                anyhow::ensure!(
                    engine.query_status()?.process_id != Some(pid),
                    "Engine did not start a new process"
                );
            }
            Ok(())
        })();
        if web_running {
            let s = web.as_ref().unwrap();
            s.start::<&str>(&[])?;
            wait(s, ServiceState::Running)?;
        }
        result
    }
}
