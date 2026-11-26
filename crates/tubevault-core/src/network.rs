use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use std::process::Stdio;

use tokio::process::Command;

pub type NetworkProbe = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = DetectedNetwork> + Send>> + Send + Sync>;

use crate::models::{
    KnownNetworkRule, NetworkPolicyMode, NetworkStatus, Settings, UnknownNetworkBehavior,
};
use crate::{connectivity, CoreRuntime};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DetectedNetwork {
    pub is_online: bool,
    pub ssid: Option<String>,
    pub ssid_redacted: bool,
    pub interface_name: Option<String>,
    pub is_hotspot: bool,
}

impl DetectedNetwork {
    pub fn online() -> Self {
        Self {
            is_online: true,
            ..Self::default()
        }
    }
}

pub fn evaluate_policy(
    detected: &DetectedNetwork,
    settings: &Settings,
    rules: &[KnownNetworkRule],
) -> NetworkStatus {
    let matched_rule = rules.iter().find(|rule| {
        rule.ssid.as_deref().is_some_and(|ssid| {
            detected.ssid.as_deref().is_some_and(|detected| detected == ssid)
        }) || rule.interface_name.as_deref().is_some_and(|interface| {
            detected.interface_name.as_deref().is_some_and(|detected| detected == interface)
        }) || (rule.is_hotspot && detected.is_hotspot)
    });
    let mut downloads_allowed = match settings.network_policy_mode {
        NetworkPolicyMode::AllowAll => matched_rule.map_or(true, |rule| rule.allowed),
        NetworkPolicyMode::Allowlist => match matched_rule {
            Some(rule) => rule.allowed,
            None if settings.unknown_network_behavior == UnknownNetworkBehavior::Allow => true,
            None => false,
        },
        NetworkPolicyMode::Blocklist => match matched_rule {
            Some(rule) => rule.allowed,
            None => settings.unknown_network_behavior == UnknownNetworkBehavior::Allow,
        },
    };
    let mut block_reason = (!downloads_allowed).then(|| match matched_rule {
        Some(rule) => format!("Netzwerk \"{}\" ist durch eine Regel blockiert", rule.name),
        None => "Unbekanntes Netzwerk ist durch die Netzwerkrichtlinie pausiert".into(),
    });
    if !detected.is_online {
        downloads_allowed = false;
        block_reason = Some("Keine Internetverbindung".into());
    }
    NetworkStatus {
        is_online: detected.is_online,
        ssid: detected.ssid.clone(),
        ssid_redacted: detected.ssid_redacted,
        interface_name: detected.interface_name.clone(),
        is_hotspot: detected.is_hotspot,
        downloads_allowed,
        block_reason,
        matched_rule_id: matched_rule.map(|rule| rule.id.clone()),
    }
}

pub async fn detect_network() -> DetectedNetwork {
    #[cfg(target_os = "macos")]
    let (interface_name, summary) = wifi_details().await;
    #[cfg(not(target_os = "macos"))]
    let (interface_name, summary): (Option<String>, String) = (None, String::new());
    let summary = parse_wifi_summary(&summary);
    let ssid_redacted = summary.ssid_redacted;
    let ssid = if ssid_redacted { None } else { summary.ssid };
    let interface_name = summary.interface_name.or(interface_name);
    DetectedNetwork {
        is_online: connectivity::check_connectivity().await,
        ssid,
        ssid_redacted,
        interface_name,
        is_hotspot: summary.is_hotspot,
    }
}

pub(crate) async fn current_status(runtime: &CoreRuntime) -> NetworkStatus {
    runtime.current_network_status().await
}

pub(crate) fn spawn_network_monitor(runtime: CoreRuntime, queue: crate::queue::DownloadQueue) {
    tokio::spawn(async move {
        loop {
            let status = current_status(&runtime).await;
            let changed = runtime
                .network_status
                .read()
                .map(|previous| previous.as_ref() != Some(&status))
                .unwrap_or(true);
            if changed {
                runtime.set_network_status(status.clone());
                runtime.emit(crate::models::CoreEvent::NetworkStatusChanged(status.clone()));
                if let Err(error) = queue.on_network_status_changed(&status).await {
                    tracing::warn!(%error, "Netzwerkstatus konnte nicht auf die Warteschlange angewendet werden");
                }
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

#[derive(Default)]
struct WifiSummary {
    ssid: Option<String>,
    ssid_redacted: bool,
    interface_name: Option<String>,
    is_hotspot: bool,
}

fn parse_wifi_summary(summary: &str) -> WifiSummary {
    let mut result = WifiSummary::default();
    for line in summary.lines() {
        let line = line.trim();
        if let Some(ssid) = value_after_key(line, "SSID") {
            if ssid.eq_ignore_ascii_case("<redacted>") {
                result.ssid_redacted = true;
                result.ssid = None;
            } else {
                result.ssid = Some(unquote(ssid));
            }
        }
        if let Some(interface) = value_after_key(line, "Interface") {
            result.interface_name = Some(unquote(interface));
        }
        if line.contains("IsHotspot")
            && (line.contains("1") || line.to_ascii_lowercase().contains("true"))
            || line.contains("Hotspot") && line.contains("true")
            || line.contains("Carrier Bundle")
        {
            result.is_hotspot = true;
        }
    }
    result
}

fn value_after_key<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (candidate, value) = line.split_once(':')?;
    (candidate.trim().trim_matches(|c| c == '<' || c == '>') == key)
        .then(|| value.trim())
        .filter(|value| !value.is_empty())
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches('"').to_string()
}

#[cfg(target_os = "macos")]
async fn wifi_details() -> (Option<String>, String) {
    let ports = command_output("networksetup", &["-listallhardwareports"]).await;
    let interface = wifi_interface(&ports);
    let summary = match interface.as_deref() {
        Some(interface) => {
            let mut summary = command_output("ipconfig", &["getsummary", interface]).await;
            let interfaces = command_output("scutil", &["--nwi"]).await;
            summary.push('\n');
            summary.push_str(&interfaces);
            summary
        }
        None => command_output("scutil", &["--nwi"]).await,
    };
    (interface, summary)
}

#[cfg(target_os = "macos")]
async fn command_output(command: &str, args: &[&str]) -> String {
    match Command::new(command)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
    {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout).into_owned(),
        Ok(output) => {
            tracing::debug!(%command, status = %output.status, "Netzwerk-Befehl ohne verwertbares Ergebnis");
            String::new()
        }
        Err(error) => {
            tracing::debug!(%command, %error, "Netzwerk-Befehl nicht verfügbar");
            String::new()
        }
    }
}

#[cfg(target_os = "macos")]
fn wifi_interface(hardware_ports: &str) -> Option<String> {
    let mut wifi = false;
    for line in hardware_ports.lines() {
        if line.starts_with("Hardware Port:") {
            wifi = line.contains("Wi-Fi") || line.contains("AirPort");
        } else if wifi {
            if let Some(interface) = line.trim().strip_prefix("Device:") {
                return Some(interface.trim().to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::UnknownNetworkBehavior;

    fn rule(id: &str, ssid: Option<&str>, allowed: bool) -> KnownNetworkRule {
        KnownNetworkRule {
            id: id.into(),
            name: format!("Regel {}", id),
            ssid: ssid.map(str::to_string),
            interface_name: None,
            is_hotspot: false,
            allowed,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    fn settings(mode: NetworkPolicyMode, unknown: UnknownNetworkBehavior) -> Settings {
        Settings {
            network_policy_mode: mode,
            unknown_network_behavior: unknown,
            ..Settings::default()
        }
    }

    #[test]
    fn evaluates_modes_unknown_networks_and_explicit_rules() {
        let detected = DetectedNetwork { ssid: Some("Zuhause".into()), ..DetectedNetwork::online() };
        let allowed = rule("home", Some("Zuhause"), true);
        let blocked = rule("blocked", Some("Zuhause"), false);
        assert!(evaluate_policy(&detected, &settings(NetworkPolicyMode::AllowAll, UnknownNetworkBehavior::Pause), &[]).downloads_allowed);
        assert!(!evaluate_policy(&detected, &settings(NetworkPolicyMode::AllowAll, UnknownNetworkBehavior::Allow), &[blocked.clone()]).downloads_allowed);
        assert!(evaluate_policy(&detected, &settings(NetworkPolicyMode::Allowlist, UnknownNetworkBehavior::Pause), &[allowed.clone()]).downloads_allowed);
        assert!(evaluate_policy(&detected, &settings(NetworkPolicyMode::Allowlist, UnknownNetworkBehavior::Allow), &[]).downloads_allowed);
        let unknown = DetectedNetwork { ssid: Some("Cafe".into()), ..DetectedNetwork::online() };
        assert!(!evaluate_policy(&unknown, &settings(NetworkPolicyMode::Allowlist, UnknownNetworkBehavior::Pause), &[allowed.clone()]).downloads_allowed);
        assert!(evaluate_policy(&unknown, &settings(NetworkPolicyMode::Allowlist, UnknownNetworkBehavior::Allow), &[allowed]).downloads_allowed);
        assert!(!evaluate_policy(&unknown, &settings(NetworkPolicyMode::Blocklist, UnknownNetworkBehavior::Pause), &[]).downloads_allowed);
        assert!(evaluate_policy(&unknown, &settings(NetworkPolicyMode::Blocklist, UnknownNetworkBehavior::Allow), &[]).downloads_allowed);
        let offline = DetectedNetwork { ssid: Some("Zuhause".into()), ..DetectedNetwork::default() };
        assert!(!evaluate_policy(&offline, &settings(NetworkPolicyMode::AllowAll, UnknownNetworkBehavior::Allow), &[]).is_online);
        assert!(!evaluate_policy(&offline, &settings(NetworkPolicyMode::AllowAll, UnknownNetworkBehavior::Allow), &[]).downloads_allowed);
    }

    #[test]
    fn redacts_redacted_ssids_and_recognizes_hotspots() {
        let parsed = parse_wifi_summary(" SSID : <redacted>\n Interface : en0\n IsHotspot : true\n");
        assert_eq!(parsed.ssid, None);
        assert!(parsed.ssid_redacted);
        assert_eq!(parsed.interface_name.as_deref(), Some("en0"));
        assert!(parsed.is_hotspot);
    }
}
