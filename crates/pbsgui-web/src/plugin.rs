//! Discovery for PBS integration draft 0.1. This does not expose engine operations.
//! The route uses the existing authenticated same-origin session middleware.
pub fn manifest() -> serde_json::Value {
    serde_json::from_str(include_str!("../../../plugins/pbs/manifest.json"))
        .expect("embedded PBS plugin manifest must be valid JSON")
}

#[cfg(test)]
mod tests {
    #[test]
    fn advertises_draft_remote_agent_contract() {
        let manifest = super::manifest();
        assert_eq!(manifest["protocol"], "0.1");
        assert_eq!(manifest["runtime"], "remote-agent");
        assert_eq!(manifest["id"], "com.cormierconsulting.pbsgui");
    }
}
