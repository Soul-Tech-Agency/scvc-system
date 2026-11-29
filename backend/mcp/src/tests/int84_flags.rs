use super::SECRET;
use crate::config::Config;

fn state(service_contracts: Option<&str>, cameras: Option<&str>) -> crate::tools::State {
    let config = Config::from_lookup(|name| {
        Some(match name {
            "BIND_ADDRESS" => "127.0.0.1:0".to_owned(),
            "MCP_PUBLIC_URL" => "https://mcp.example.com/mcp".to_owned(),
            "API_INTERNAL_URL" => "http://127.0.0.1:1".to_owned(),
            "API_PUBLIC_URL" => "https://api.example.com".to_owned(),
            "MCP_INTROSPECTION_SECRET" => SECRET.to_owned(),
            "FEATURE_SERVICE_CONTRACTS" => service_contracts?.to_owned(),
            "FEATURE_CAMERAS" => cameras?.to_owned(),
            _ => return None,
        })
    })
    .unwrap();
    crate::state(&config).unwrap()
}

fn offers(state: &crate::tools::State) -> (bool, bool) {
    let service_contracts = state
        .catalog
        .operations()
        .any(|operation| operation.path.starts_with("/service-"));
    let cameras = state.catalog.operations().any(|operation| {
        operation.module == "monitoring" || operation.path.starts_with("/cameras")
    });
    (service_contracts, cameras)
}

#[test]
fn the_two_flags_are_independent_in_the_catalog() {
    for (service_contracts, cameras, expected) in [
        (None, None, (false, false)),
        (Some("false"), Some("false"), (false, false)),
        (Some("true"), None, (true, false)),
        (None, Some("true"), (false, true)),
        (Some("true"), Some("false"), (true, false)),
        (Some("false"), Some("true"), (false, true)),
        (Some("true"), Some("true"), (true, true)),
    ] {
        let state = state(service_contracts, cameras);
        assert_eq!(
            offers(&state),
            expected,
            "{service_contracts:?} {cameras:?}"
        );
        assert!(state.catalog.get("finance_title_list").is_some());
    }
}
