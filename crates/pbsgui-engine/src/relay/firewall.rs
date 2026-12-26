//! One controller-side Windows Firewall rule per enrolled SQL host.
use anyhow::{ensure, Context};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::{net::IpAddr, time::Duration};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Grant {
    id: String,
    address: IpAddr,
}

fn host_address(address: IpAddr) -> anyhow::Result<IpAddr> {
    let address = address.to_canonical();
    ensure!(
        !address.is_unspecified()
            && !address.is_loopback()
            && !address.is_multicast()
            && match address {
                IpAddr::V4(ip) => !ip.is_broadcast() && !ip.is_link_local(),
                IpAddr::V6(ip) => !ip.is_unicast_link_local(),
            },
        "Use the SQL host's routable unicast address as seen by the controller"
    );
    Ok(address)
}

pub(crate) async fn resolve_sql_host(host: &str) -> anyhow::Result<IpAddr> {
    if let Ok(address) = host.parse() {
        return host_address(address);
    }
    let hostname = host.strip_suffix('.').unwrap_or(host);
    ensure!(
        hostname.len() <= 253
            && hostname.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            }),
        "Enter a SQL host IP address or DNS name without a port or network range"
    );
    let mut addresses =
        tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, 0)))
            .await
            .context("SQL host DNS resolution timed out")?
            .context("The controller could not resolve the SQL host")?
            .map(|socket| socket.ip().to_canonical());
    let address = addresses
        .next()
        .context("SQL host DNS returned no address")?;
    ensure!(
        addresses.all(|other| other == address),
        "The SQL hostname resolves to multiple addresses. Enter the single source IP the controller sees"
    );
    host_address(address)
}

impl Grant {
    pub(super) fn new(address: IpAddr) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            address,
        }
    }

    pub(super) async fn install(&self, port: u16) -> anyhow::Result<()> {
        self.apply(port, false).await
    }

    pub(super) async fn remove(&self, port: u16) -> anyhow::Result<()> {
        self.apply(port, true).await
    }

    async fn apply(&self, port: u16, remove: bool) -> anyhow::Result<()> {
        let result = crate::port_access::powershell(self.script(port, remove)?).await?;
        ensure!(
            result.success,
            "Controller relay firewall rule: {}",
            result.stderr.trim()
        );
        Ok(())
    }

    fn script(&self, port: u16, remove: bool) -> anyhow::Result<String> {
        ensure!(port > 0, "Invalid relay port");
        let address = host_address(self.address)?;
        let id = uuid::Uuid::parse_str(&self.id).context("Invalid relay firewall rule ID")?;
        let program = std::env::current_exe()?;
        let data = serde_json::to_vec(&serde_json::json!({
            "name": format!("PBSGui-Relay-{id}"),
            "address": address.to_string(),
            "single_host_prefix": if address.is_ipv4() { 32 } else { 128 },
            "port": port,
            "program": program,
            "remove": remove
        }))?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(data);
        Ok(SCRIPT.replace("@@DATA@@", &encoded))
    }
}

const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$env:PSModulePath = "$PSHOME\Modules"
Import-Module "$PSHOME\Modules\NetSecurity\NetSecurity.psd1"
$data = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('@@DATA@@')) | ConvertFrom-Json
$group = 'PBSGui Relay Enrollment'
$description = "Managed by PBSGui relay enrollment $($data.name)"
$rules = @(Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object { $_.Name -ceq $data.name })
if ($rules.Count -gt 1 -or ($rules.Count -eq 1 -and ($rules[0].Group -cne $group -or $rules[0].Description -cne $description))) {
    throw "Rule $($data.name) has different ownership. Review it in Windows Firewall."
}
if ($data.remove) {
    if ($rules.Count -eq 1) { $rules[0] | Remove-NetFirewallRule }
    return
}
$rule = if ($rules.Count -eq 1) { $rules[0] } else {
    New-NetFirewallRule -PolicyStore PersistentStore -Name $data.name -DisplayName "PBSGui relay TCP $($data.port) from $($data.address)" -Group $group -Description $description -Enabled True -Direction Inbound -Action Allow -Profile Domain,Private -Protocol TCP -LocalPort $data.port -Program $data.program -RemoteAddress $data.address
}
$port = $rule | Get-NetFirewallPortFilter
$app = $rule | Get-NetFirewallApplicationFilter
$remote = @(($rule | Get-NetFirewallAddressFilter).RemoteAddress)
$profiles = ([string]$rule.Profile) -split ',\s*'
if ($rule.Enabled -ne 'True' -or $rule.Direction -ne 'Inbound' -or $rule.Action -ne 'Allow' -or
    (Compare-Object @('Domain','Private') $profiles) -or $port.Protocol -notin @('TCP','6') -or
    $port.LocalPort -ne [string]$data.port -or $app.Program -ine $data.program -or
    $remote.Count -ne 1 -or $remote[0] -notin @($data.address, "$($data.address)/$($data.single_host_prefix)")) {
    throw 'The controller firewall rule did not match the confirmed SQL host, relay port and program.'
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn firewall_source_accepts_one_host_and_rejects_broad_values() {
        for address in ["192.0.2.5", "2001:db8::5"] {
            assert_eq!(
                resolve_sql_host(address).await.unwrap().to_string(),
                address
            );
        }
        assert_eq!(
            resolve_sql_host("::ffff:192.0.2.5")
                .await
                .unwrap()
                .to_string(),
            "192.0.2.5"
        );
        for value in [
            "",
            "192.0.2.0/24",
            "192.0.2.5:8317",
            "*.example.com",
            "192.0.2.5,192.0.2.6",
            "0.0.0.0",
            "::",
            "127.0.0.1",
            "::ffff:127.0.0.1",
            "255.255.255.255",
            "224.0.0.1",
            "fe80::1",
        ] {
            assert!(resolve_sql_host(value).await.is_err(), "{value}");
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn powershell_scopes_enrollment_to_one_host_and_preserves_foreign_rules() {
        let rule = Grant::new("192.0.2.5".parse().unwrap());
        let install = rule.script(8317, false).unwrap();
        let remove = rule.script(8317, true).unwrap();
        let mocks = r#"
$script:fixture = $null
function Import-Module {}
function Get-NetFirewallRule {
    param($PolicyStore)
    if ($PolicyStore -ne 'PersistentStore') { throw 'Unexpected policy store' }
    if ($script:fixture) { $script:fixture }
}
function New-NetFirewallRule {
    param($PolicyStore,$Name,$DisplayName,$Group,$Description,$Enabled,$Direction,$Action,$Profile,$Protocol,$LocalPort,$Program,$RemoteAddress)
    if ($PolicyStore -ne 'PersistentStore' -or $Direction -ne 'Inbound' -or $Action -ne 'Allow' -or
        $Protocol -ne 'TCP' -or $LocalPort -ne 8317 -or
        $RemoteAddress -cne '192.0.2.5' -or $Program -notlike '*.exe' -or
        (Compare-Object @('Domain','Private') $Profile)) { throw 'Too much firewall access' }
    $script:fixture = [pscustomobject]@{Name=$Name; Group=$Group; Description=$Description; Enabled=$Enabled; Direction=$Direction; Action=$Action; Profile=($Profile -join ', '); Protocol=$Protocol; LocalPort=$LocalPort; Program=$Program; RemoteAddress=$RemoteAddress}
    $script:fixture
}
function Get-NetFirewallPortFilter { param([Parameter(ValueFromPipeline)]$Rule) process { $Rule } }
function Get-NetFirewallApplicationFilter { param([Parameter(ValueFromPipeline)]$Rule) process { $Rule } }
function Get-NetFirewallAddressFilter { param([Parameter(ValueFromPipeline)]$Rule) process { $Rule } }
function Remove-NetFirewallRule {
    param([Parameter(ValueFromPipeline)]$Rule)
    process {
        if ($Rule -ne $script:fixture) { throw 'Wrong rule removed' }
        $script:fixture = $null
    }
}
"#;
        let result = crate::port_access::powershell(format!(
            r#"{mocks}
& {{ {install} }}
if (-not $script:fixture) {{ throw 'Missing relay rule' }}
$description = $script:fixture.Description
$script:fixture.Description = 'Foreign rule'
$refused = $false
try {{ & {{ {remove} }} }} catch {{ $refused = $true }}
if (-not $refused -or -not $script:fixture) {{ throw 'Changed a foreign rule' }}
$script:fixture.Description = $description
& {{ {remove} }}
if ($script:fixture) {{ throw 'Owned rule was not removed' }}
"#
        ))
        .await
        .unwrap();
        assert!(result.success, "{}", result.stderr);
    }
}
