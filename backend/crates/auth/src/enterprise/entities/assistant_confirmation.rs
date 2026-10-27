use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::secret::{Secret, SecretHash};

pub const TOKEN_PREFIX: &str = "scc_";
pub const LIFETIME: TimeDelta = TimeDelta::minutes(10);
pub const MAX_ITEMS: usize = 100;
pub const RUNNING_LEASE: TimeDelta = TimeDelta::minutes(2);
const MAX_PATH: usize = 2048;
const MAX_TOOL: usize = 64;

pub fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let fields: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", Value::String(key.clone()), canonical(&map[key])))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        scalar => scalar.to_string(),
    }
}

fn sha256(value: &Value) -> String {
    hex::encode(Sha256::digest(canonical(value).as_bytes()))
}

pub fn item_sha256(method: &str, path: &str, body: &Value) -> String {
    sha256(&json!({ "method": method, "path": path, "body": body }))
}

pub fn batch_sha256<'a>(item_hashes: impl IntoIterator<Item = &'a str>) -> String {
    sha256(&Value::Array(
        item_hashes
            .into_iter()
            .map(|hash| Value::String(hash.to_string()))
            .collect(),
    ))
}

pub fn assistant_write_permission(method: &str, path: &str) -> Option<&'static str> {
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    match (method.to_ascii_uppercase().as_str(), segments.as_slice()) {
        ("POST", ["partners"]) => Some("partner:create"),
        ("POST", ["titles"]) => Some("title:create"),
        ("PATCH", ["partners", id]) if Uuid::parse_str(id).is_ok() => Some("partner:update"),
        ("PATCH", ["titles", id]) if Uuid::parse_str(id).is_ok() => Some("title:update"),
        _ => None,
    }
}

pub fn is_assistant_write(method: &str, path: &str) -> bool {
    assistant_write_permission(method, path).is_some()
}

pub fn answer_summary(response: &Value) -> Value {
    let mut summary = serde_json::Map::new();
    if let Some(id) = response["data"].get("id") {
        summary.insert("data".to_string(), json!({ "id": id }));
    }
    if let Some(error) = response.get("error") {
        let kept: serde_json::Map<String, Value> = ["code", "message"]
            .into_iter()
            .filter_map(|key| Some((key.to_string(), error.get(key)?.clone())))
            .collect();
        summary.insert("error".to_string(), Value::Object(kept));
    }
    Value::Object(summary)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemInput {
    pub method: String,
    pub path: String,
    pub body: Value,
}

impl ItemInput {
    fn sha256(&self) -> Result<String, DomainError> {
        let method = self.method.to_ascii_uppercase();
        if !is_assistant_write(&method, &self.path) {
            return Err(invalid(
                "items",
                "O assistente só cadastra e edita parceiros e contas.",
            ));
        }
        if !self.path.starts_with('/')
            || self.path.len() > MAX_PATH
            || self
                .path
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(invalid("items", "Caminho de item inválido."));
        }
        Ok(item_sha256(&method, &self.path, &self.body))
    }
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmationOwner {
    pub user_id: Uuid,
    pub company_id: Uuid,
    pub connection_id: Uuid,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemState {
    Pending,
    Running { started_at: DateTime<Utc> },
    Done { status: u16, response: Value },
    Failed { status: u16, response: Value },
}

impl ItemState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running { .. } => "running",
            Self::Done { .. } => "done",
            Self::Failed { .. } => "failed",
        }
    }

    fn finished(&self) -> bool {
        matches!(self, Self::Done { .. } | Self::Failed { .. })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfirmationItem {
    pub index: i32,
    pub item_sha256: String,
    pub state: ItemState,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistantConfirmation {
    pub id: Uuid,
    pub token_hash: SecretHash,
    pub batch_sha256: String,
    pub owner: ConfirmationOwner,
    pub tool: String,
    pub items: Vec<ConfirmationItem>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotFound,
    Changed,
    Expired,
    Used,
    Running,
    Unconfirmed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Claim {
    Run,
    Replay { status: u16, response: Value },
}

pub struct ItemClaim<'a> {
    pub batch_sha256: &'a str,
    pub index: i32,
    pub item_sha256: &'a str,
}

impl AssistantConfirmation {
    pub fn issue(
        owner: ConfirmationOwner,
        tool: &str,
        items: &[ItemInput],
        secret: &Secret,
        now: DateTime<Utc>,
    ) -> Result<(String, Self), DomainError> {
        let tool = tool.trim();
        if tool.is_empty() || tool.len() > MAX_TOOL {
            return Err(invalid("tool", "Informe a ferramenta da prévia."));
        }
        if items.is_empty() || items.len() > MAX_ITEMS {
            return Err(invalid("items", "Envie de 1 a 100 itens por prévia."));
        }
        let hashes = items
            .iter()
            .map(ItemInput::sha256)
            .collect::<Result<Vec<_>, _>>()?;
        let token = format!("{TOKEN_PREFIX}{}", secret.as_str());
        let confirmation = Self {
            id: Uuid::now_v7(),
            token_hash: SecretHash::of(&token),
            batch_sha256: batch_sha256(hashes.iter().map(String::as_str)),
            owner,
            tool: tool.to_string(),
            items: hashes
                .into_iter()
                .zip(0..)
                .map(|(item_sha256, index)| ConfirmationItem {
                    index,
                    item_sha256,
                    state: ItemState::Pending,
                })
                .collect(),
            created_at: now,
            expires_at: now + LIFETIME,
        };
        Ok((token, confirmation))
    }

    pub fn claim(
        &self,
        owner: ConfirmationOwner,
        request: &ItemClaim<'_>,
        now: DateTime<Utc>,
    ) -> Result<Claim, Refusal> {
        if self.owner != owner {
            return Err(Refusal::NotFound);
        }
        if now >= self.expires_at {
            return Err(Refusal::Expired);
        }
        if self.items.iter().all(|item| item.state.finished()) {
            return Err(Refusal::Used);
        }
        let item = self
            .items
            .iter()
            .find(|item| item.index == request.index)
            .filter(|item| {
                request.batch_sha256 == self.batch_sha256 && request.item_sha256 == item.item_sha256
            })
            .ok_or(Refusal::Changed)?;
        match &item.state {
            ItemState::Pending => Ok(Claim::Run),
            ItemState::Running { started_at } if now - *started_at >= RUNNING_LEASE => {
                Err(Refusal::Unconfirmed)
            }
            ItemState::Running { .. } => Err(Refusal::Running),
            ItemState::Done { status, response } | ItemState::Failed { status, response } => {
                Ok(Claim::Replay {
                    status: *status,
                    response: response.clone(),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn secret() -> Secret {
        Secret::generate(|bytes| {
            bytes.fill(7);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    fn owner() -> ConfirmationOwner {
        ConfirmationOwner {
            user_id: Uuid::from_u128(1),
            company_id: Uuid::from_u128(2),
            connection_id: Uuid::from_u128(3),
        }
    }

    fn item(name: &str) -> ItemInput {
        ItemInput {
            method: "post".to_string(),
            path: "/partners".to_string(),
            body: json!({ "name": name, "types": ["producer"] }),
        }
    }

    fn issued(items: &[ItemInput]) -> AssistantConfirmation {
        AssistantConfirmation::issue(owner(), "party_preview_partners", items, &secret(), now())
            .unwrap()
            .1
    }

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    fn claim_of(confirmation: &AssistantConfirmation, index: i32) -> ItemClaim<'_> {
        ItemClaim {
            batch_sha256: &confirmation.batch_sha256,
            index,
            item_sha256: &confirmation.items[index as usize].item_sha256,
        }
    }

    #[test]
    fn canonical_json_sorts_keys_at_every_level_and_keeps_array_order() {
        let value = json!({ "b": [2, { "z": 1, "a": "é\"" }], "a": null });
        assert_eq!(canonical(&value), r#"{"a":null,"b":[2,{"a":"é\"","z":1}]}"#);
    }

    #[test]
    fn hashes_are_the_published_test_vector() {
        let item = item_sha256(
            "POST",
            "/partners",
            &json!({ "name": "Ana", "types": ["producer"] }),
        );
        assert_eq!(
            item,
            hex::encode(Sha256::digest(
                br#"{"body":{"name":"Ana","types":["producer"]},"method":"POST","path":"/partners"}"#
            ))
        );
        assert_eq!(
            batch_sha256([item.as_str()]),
            hex::encode(Sha256::digest(format!(r#"["{item}"]"#).as_bytes()))
        );
    }

    #[test]
    fn hashes_match_the_vector_shared_with_the_mcp_server() {
        let body = json!({
            "kind": "payable",
            "partner_id": "0190a8a8-7b1c-7c3e-8f00-000000000010",
            "description": "Açúcar \"especial\" \\ 50%",
            "category_id": null,
            "installments": [
                { "due_on": "2026-11-05", "amount": 12345 },
                { "due_on": "2026-12-05", "amount": -1 }
            ],
            "version": 3
        });
        let edit = item_sha256(
            "PATCH",
            "/titles/0190a8a8-7b1c-7c3e-8f00-000000000012?x=1&y=%C3%A9",
            &body,
        );
        let empty = item_sha256("POST", "/partners", &Value::Null);

        assert_eq!(
            edit,
            "009ce487be280031f67c08fa68d84b5969fb07b4d53239a2d4f374105c6ce8b5"
        );
        assert_eq!(
            empty,
            "502f096ed37a7995985dcc364066a44aff54c7e37f161a1531ff51f35421eb0e"
        );
        assert_eq!(
            batch_sha256([edit.as_str(), empty.as_str()]),
            "e60964a6f41219150fbdef212b9bc3cae95d28397f588ae7b164f09504b3a645"
        );
    }

    #[test]
    fn issues_a_prefixed_token_for_ten_minutes_with_pending_items() {
        let (token, confirmation) = AssistantConfirmation::issue(
            owner(),
            "party_preview_partners",
            &[item("Ana"), item("Bia")],
            &secret(),
            now(),
        )
        .unwrap();
        assert!(token.starts_with("scc_"));
        assert_eq!(confirmation.token_hash, SecretHash::of(&token));
        assert_eq!(confirmation.expires_at, now() + TimeDelta::minutes(10));
        assert_eq!(confirmation.items.len(), 2);
        assert_eq!(confirmation.items[1].index, 1);
        assert_eq!(
            confirmation.items[0].item_sha256,
            item_sha256("POST", "/partners", &item("Ana").body)
        );
        assert!(
            confirmation
                .items
                .iter()
                .all(|item| item.state == ItemState::Pending)
        );
    }

    #[test]
    fn refuses_an_empty_or_oversized_batch_and_reads() {
        let issue = |items: &[ItemInput]| {
            AssistantConfirmation::issue(owner(), "tool", items, &secret(), now())
        };
        assert!(issue(&[]).is_err());
        assert!(issue(&vec![item("Ana"); 101]).is_err());
        assert!(issue(&vec![item("Ana"); 100]).is_ok());
        let mut read = item("Ana");
        read.method = "GET".to_string();
        assert!(issue(&[read]).is_err());
        let mut relative = item("Ana");
        relative.path = "partners".to_string();
        assert!(issue(&[relative]).is_err());
    }

    #[test]
    fn only_the_partners_and_titles_writes_are_issued() {
        let id = "0190a8a8-7b1c-7c3e-8f00-000000000012";
        for (method, path) in [
            ("POST", "/partners".to_string()),
            ("patch", format!("/partners/{id}")),
            ("POST", "/titles".to_string()),
            ("PATCH", format!("/titles/{id}")),
        ] {
            assert!(is_assistant_write(method, &path), "{method} {path}");
        }
        for (method, path) in [
            ("PATCH", "/me".to_string()),
            ("DELETE", "/me".to_string()),
            ("PUT", format!("/titles/{id}")),
            ("DELETE", format!("/partners/{id}")),
            ("POST", format!("/titles/{id}/status")),
            (
                "PATCH",
                "/partners/0190a8a8%2D7b1c-7c3e-8f00-000000000012".to_string(),
            ),
            ("POST", "/partners?x=1".to_string()),
            ("POST", "/partners/".to_string()),
        ] {
            assert!(!is_assistant_write(method, &path), "{method} {path}");
        }
    }

    #[test]
    fn a_pending_item_runs_and_a_finished_one_replays_its_answer() {
        let mut confirmation = issued(&[item("Ana"), item("Bia")]);
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 0), now()),
            Ok(Claim::Run)
        );
        confirmation.items[0].state = ItemState::Done {
            status: 201,
            response: json!({ "data": { "id": 1 } }),
        };
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 0), now()),
            Ok(Claim::Replay {
                status: 201,
                response: json!({ "data": { "id": 1 } })
            })
        );
    }

    #[test]
    fn a_running_item_conflicts_and_after_the_lease_is_unconfirmed() {
        let mut confirmation = issued(&[item("Ana")]);
        confirmation.items[0].state = ItemState::Running { started_at: now() };
        let claim = claim_of(&confirmation, 0);
        assert_eq!(
            confirmation.claim(owner(), &claim, now()),
            Err(Refusal::Running)
        );
        assert_eq!(
            confirmation.claim(owner(), &claim, now() + RUNNING_LEASE),
            Err(Refusal::Unconfirmed)
        );
    }

    #[test]
    fn a_changed_batch_or_item_or_unknown_index_is_refused() {
        let confirmation = issued(&[item("Ana"), item("Bia")]);
        let other = item_sha256("POST", "/partners", &item("Carla").body);
        let changed_item = ItemClaim {
            item_sha256: &other,
            ..claim_of(&confirmation, 0)
        };
        let changed_batch = ItemClaim {
            batch_sha256: &other,
            ..claim_of(&confirmation, 0)
        };
        let unknown = ItemClaim {
            index: 2,
            ..claim_of(&confirmation, 0)
        };
        for claim in [changed_item, changed_batch, unknown] {
            assert_eq!(
                confirmation.claim(owner(), &claim, now()),
                Err(Refusal::Changed)
            );
        }
    }

    #[test]
    fn another_member_company_or_connection_is_not_found() {
        let confirmation = issued(&[item("Ana")]);
        let claim = claim_of(&confirmation, 0);
        let others = [
            ConfirmationOwner {
                user_id: Uuid::from_u128(9),
                ..owner()
            },
            ConfirmationOwner {
                company_id: Uuid::from_u128(9),
                ..owner()
            },
            ConfirmationOwner {
                connection_id: Uuid::from_u128(9),
                ..owner()
            },
        ];
        for other in others {
            assert_eq!(
                confirmation.claim(other, &claim, now()),
                Err(Refusal::NotFound)
            );
        }
    }

    #[test]
    fn an_expired_token_is_refused() {
        let confirmation = issued(&[item("Ana")]);
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 0), now() + LIFETIME),
            Err(Refusal::Expired)
        );
    }

    #[test]
    fn once_every_item_finished_the_token_is_used() {
        let mut confirmation = issued(&[item("Ana"), item("Bia")]);
        confirmation.items[0].state = ItemState::Done {
            status: 201,
            response: Value::Null,
        };
        confirmation.items[1].state = ItemState::Failed {
            status: 422,
            response: Value::Null,
        };
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 0), now()),
            Err(Refusal::Used)
        );
    }
}
