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

pub fn batch_sha256_with_summary(item_hashes: &[String], summary: &[Vec<String>]) -> String {
    sha256(&json!({ "items": item_hashes, "summary": summary }))
}

pub const MAX_SUMMARY_LINES: usize = 40;
pub const MAX_SUMMARY_BYTES: usize = 8 * 1024;

const WRITE_METHODS: [&str; 4] = ["POST", "PUT", "PATCH", "DELETE"];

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
    pub summary: Option<Vec<String>>,
}

impl ItemInput {
    fn checked_summary(&self) -> Result<Vec<String>, DomainError> {
        let lines = self.summary.clone().unwrap_or_default();
        let bytes: usize = lines.iter().map(String::len).sum();
        if lines.len() > MAX_SUMMARY_LINES || bytes > MAX_SUMMARY_BYTES {
            return Err(invalid(
                "summary",
                "O resumo de cada item tem até 40 linhas e 8 KiB.",
            ));
        }
        Ok(lines)
    }

    fn sha256(&self) -> Result<String, DomainError> {
        let method = self.method.to_ascii_uppercase();
        if !WRITE_METHODS.contains(&method.as_str()) {
            return Err(invalid("items", "Cada item precisa ser uma gravação."));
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    Required,
    Approved,
    Refused,
}

impl Approval {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Approved => "approved",
            Self::Refused => "refused",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "required" => Self::Required,
            "approved" => Self::Approved,
            "refused" => Self::Refused,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalState {
    Awaiting,
    Approved,
    Refused,
    Expired,
    Used,
}

impl ApprovalState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Awaiting => "awaiting",
            Self::Approved => "approved",
            Self::Refused => "refused",
            Self::Expired => "expired",
            Self::Used => "used",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistantConfirmation {
    pub id: Uuid,
    pub token_hash: SecretHash,
    pub batch_sha256: String,
    pub owner: ConfirmationOwner,
    pub tool: String,
    pub items: Vec<ConfirmationItem>,
    pub summary: Option<Vec<Vec<String>>>,
    pub approval: Option<Approval>,
    pub decided_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotFound,
    Changed,
    ChangedPartlySaved,
    Expired,
    Used,
    Running,
    Unconfirmed,
    AwaitingApproval,
    Refused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionRefusal {
    NotFound,
    NotAwaiting,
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
        approval_required: bool,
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
        if approval_required
            && items
                .iter()
                .any(|item| item.summary.as_ref().is_none_or(|lines| lines.is_empty()))
        {
            return Err(invalid(
                "summary",
                "Uma confirmação que o membro aprova na tela precisa do resumo de cada item.",
            ));
        }
        let summary = if items.iter().any(|item| item.summary.is_some()) {
            Some(
                items
                    .iter()
                    .map(ItemInput::checked_summary)
                    .collect::<Result<Vec<_>, _>>()?,
            )
        } else {
            None
        };
        let batch = match &summary {
            Some(summary) => batch_sha256_with_summary(&hashes, summary),
            None => batch_sha256(hashes.iter().map(String::as_str)),
        };
        let token = format!("{TOKEN_PREFIX}{}", secret.as_str());
        let confirmation = Self {
            id: Uuid::now_v7(),
            token_hash: SecretHash::of(&token),
            batch_sha256: batch,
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
            summary,
            approval: approval_required.then_some(Approval::Required),
            decided_at: None,
            created_at: now,
            expires_at: now + LIFETIME,
        };
        Ok((token, confirmation))
    }

    pub fn used(&self) -> bool {
        self.items.iter().all(|item| item.state.finished())
    }

    fn partly_saved(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item.state, ItemState::Done { .. }))
    }

    pub fn approval_state(&self, now: DateTime<Utc>) -> Option<ApprovalState> {
        Some(match self.approval? {
            Approval::Refused => ApprovalState::Refused,
            _ if self.used() => ApprovalState::Used,
            Approval::Approved => ApprovalState::Approved,
            Approval::Required if now >= self.expires_at => ApprovalState::Expired,
            Approval::Required => ApprovalState::Awaiting,
        })
    }

    pub fn viewable_by(&self, user_id: Uuid, company_id: Uuid) -> bool {
        self.approval.is_some()
            && self.owner.user_id == user_id
            && self.owner.company_id == company_id
    }

    pub fn decide(
        &mut self,
        user_id: Uuid,
        company_id: Uuid,
        approve: bool,
        now: DateTime<Utc>,
    ) -> Result<(), DecisionRefusal> {
        if !self.viewable_by(user_id, company_id) {
            return Err(DecisionRefusal::NotFound);
        }
        if self.approval_state(now) != Some(ApprovalState::Awaiting) {
            return Err(DecisionRefusal::NotAwaiting);
        }
        self.approval = Some(if approve {
            Approval::Approved
        } else {
            Approval::Refused
        });
        self.decided_at = Some(now);
        Ok(())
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
        let item = self
            .items
            .iter()
            .find(|item| item.index == request.index)
            .filter(|item| {
                request.batch_sha256 == self.batch_sha256 && request.item_sha256 == item.item_sha256
            });
        if let Some(ItemState::Done { status, response } | ItemState::Failed { status, response }) =
            item.map(|item| &item.state)
        {
            return Ok(Claim::Replay {
                status: *status,
                response: response.clone(),
            });
        }
        let refused = self.approval == Some(Approval::Refused);
        let item = item.ok_or(if refused {
            Refusal::Refused
        } else if self.used() {
            Refusal::Used
        } else if self.partly_saved() {
            Refusal::ChangedPartlySaved
        } else {
            Refusal::Changed
        })?;
        let running = matches!(item.state, ItemState::Running { .. });
        if now >= self.expires_at && !running {
            return Err(Refusal::Expired);
        }
        if refused {
            return Err(Refusal::Refused);
        }
        if self.approval == Some(Approval::Required) {
            return Err(Refusal::AwaitingApproval);
        }
        match item.state {
            ItemState::Running { started_at } if now - started_at >= RUNNING_LEASE => {
                Err(Refusal::Unconfirmed)
            }
            ItemState::Running { .. } => Err(Refusal::Running),
            _ => Ok(Claim::Run),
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
            summary: None,
        }
    }

    fn issued(items: &[ItemInput]) -> AssistantConfirmation {
        AssistantConfirmation::issue(
            owner(),
            "party_preview_partners",
            items,
            false,
            &secret(),
            now(),
        )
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
            false,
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
            AssistantConfirmation::issue(owner(), "tool", items, false, &secret(), now())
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
    fn an_item_is_any_write_method_and_never_a_read() {
        let issue = |method: &str| {
            let mut write = item("Ana");
            write.method = method.to_string();
            AssistantConfirmation::issue(owner(), "tool", &[write], false, &secret(), now())
        };
        for method in ["POST", "put", "PATCH", "delete"] {
            assert!(issue(method).is_ok(), "{method}");
        }
        for method in ["GET", "HEAD", "OPTIONS", "TRACE", ""] {
            assert!(issue(method).is_err(), "{method}");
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
    fn a_running_item_keeps_its_answer_after_the_token_expires() {
        let mut confirmation = issued(&[item("Ana"), item("Bia")]);
        let started_at = now() + LIFETIME - TimeDelta::minutes(1);
        confirmation.items[0].state = ItemState::Running { started_at };
        for (at, refusal) in [
            (now() + LIFETIME, Refusal::Running),
            (started_at + RUNNING_LEASE, Refusal::Unconfirmed),
            (now() + TimeDelta::hours(23), Refusal::Unconfirmed),
        ] {
            assert_eq!(
                confirmation.claim(owner(), &claim_of(&confirmation, 0), at),
                Err(refusal),
                "{at}"
            );
            assert_eq!(
                confirmation.claim(owner(), &claim_of(&confirmation, 1), at),
                Err(Refusal::Expired),
                "{at}"
            );
        }
    }

    #[test]
    fn a_finished_item_replays_its_answer_after_the_token_expires() {
        let mut confirmation = issued(&[item("Ana"), item("Bia"), item("Carla")]);
        let response = json!({ "data": { "id": 1 } });
        confirmation.items[0].state = ItemState::Done {
            status: 201,
            response: response.clone(),
        };
        confirmation.items[1].state = ItemState::Failed {
            status: 422,
            response: Value::Null,
        };
        let at = now() + LIFETIME;
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 0), at),
            Ok(Claim::Replay {
                status: 201,
                response
            })
        );
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 1), at),
            Ok(Claim::Replay {
                status: 422,
                response: Value::Null
            })
        );
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 2), at),
            Err(Refusal::Expired)
        );
        for stranger in [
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
        ] {
            assert_eq!(
                confirmation.claim(stranger, &claim_of(&confirmation, 0), at),
                Err(Refusal::NotFound)
            );
        }
        let other = item_sha256("POST", "/partners", &item("Davi").body);
        let changed = ItemClaim {
            item_sha256: &other,
            ..claim_of(&confirmation, 0)
        };
        assert_eq!(
            confirmation.claim(owner(), &changed, at),
            Err(Refusal::ChangedPartlySaved)
        );
        let changed_batch = ItemClaim {
            batch_sha256: &other,
            ..claim_of(&confirmation, 0)
        };
        assert_eq!(
            confirmation.claim(owner(), &changed_batch, at),
            Err(Refusal::ChangedPartlySaved)
        );
    }

    #[test]
    fn a_changed_batch_says_that_part_was_saved_only_when_an_item_is_done() {
        let done = ItemState::Done {
            status: 201,
            response: Value::Null,
        };
        let failed = ItemState::Failed {
            status: 422,
            response: Value::Null,
        };
        let running = ItemState::Running { started_at: now() };
        let pending = ItemState::Pending;
        let cases = [
            ([&done, &pending, &pending], Refusal::ChangedPartlySaved),
            ([&pending, &done, &pending], Refusal::ChangedPartlySaved),
            ([&done, &running, &pending], Refusal::ChangedPartlySaved),
            ([&failed, &done, &running], Refusal::ChangedPartlySaved),
            ([&pending, &pending, &pending], Refusal::Changed),
            ([&running, &pending, &pending], Refusal::Changed),
            ([&failed, &pending, &pending], Refusal::Changed),
            ([&failed, &running, &pending], Refusal::Changed),
            ([&done, &failed, &done], Refusal::Used),
        ];
        let other = item_sha256("POST", "/partners", &item("Davi").body);
        for (states, refusal) in cases {
            let mut confirmation = issued(&[item("Ana"), item("Bia"), item("Carla")]);
            for (item, state) in confirmation.items.iter_mut().zip(states) {
                item.state = state.clone();
            }
            for index in 0..3 {
                let changed_item = ItemClaim {
                    item_sha256: &other,
                    ..claim_of(&confirmation, index)
                };
                let changed_batch = ItemClaim {
                    batch_sha256: &other,
                    ..claim_of(&confirmation, index)
                };
                for claim in [changed_item, changed_batch] {
                    for at in [now(), now() + LIFETIME] {
                        assert_eq!(
                            confirmation.claim(owner(), &claim, at),
                            Err(refusal),
                            "{states:?} {index} {at}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn once_every_item_finished_each_replays_and_anything_else_is_used() {
        let mut confirmation = issued(&[item("Ana"), item("Bia")]);
        confirmation.items[0].state = ItemState::Done {
            status: 201,
            response: Value::Null,
        };
        confirmation.items[1].state = ItemState::Failed {
            status: 422,
            response: Value::Null,
        };
        for at in [now(), now() + LIFETIME] {
            assert_eq!(
                confirmation.claim(owner(), &claim_of(&confirmation, 0), at),
                Ok(Claim::Replay {
                    status: 201,
                    response: Value::Null
                })
            );
        }
        let other = item_sha256("POST", "/partners", &item("Carla").body);
        let changed = ItemClaim {
            item_sha256: &other,
            ..claim_of(&confirmation, 0)
        };
        for at in [now(), now() + LIFETIME] {
            assert_eq!(
                confirmation.claim(owner(), &changed, at),
                Err(Refusal::Used)
            );
        }
    }

    fn summarized(name: &str, lines: &[&str]) -> ItemInput {
        ItemInput {
            summary: Some(lines.iter().map(|line| line.to_string()).collect()),
            ..item(name)
        }
    }

    fn approval(items: &[ItemInput]) -> AssistantConfirmation {
        let items: Vec<ItemInput> = items
            .iter()
            .map(|item| ItemInput {
                summary: Some(vec!["Emitir nota fiscal".to_string()]),
                ..item.clone()
            })
            .collect();
        AssistantConfirmation::issue(owner(), "preview_write", &items, true, &secret(), now())
            .unwrap()
            .1
    }

    #[test]
    fn a_confirmation_the_member_approves_needs_every_item_s_summary() {
        let issue = |items: &[ItemInput]| {
            AssistantConfirmation::issue(owner(), "preview_write", items, true, &secret(), now())
        };
        for items in [
            vec![item("Ana")],
            vec![summarized("Ana", &[])],
            vec![summarized("Ana", &["Emitir"]), item("Bia")],
        ] {
            assert!(
                matches!(
                    issue(&items),
                    Err(DomainError::Invalid {
                        field: "summary",
                        ..
                    })
                ),
                "{items:?}"
            );
        }
        assert!(issue(&[summarized("Ana", &["Emitir"])]).is_ok());
        assert!(
            AssistantConfirmation::issue(owner(), "tool", &[item("Ana")], false, &secret(), now())
                .is_ok()
        );
    }

    #[test]
    fn a_summary_enters_the_batch_hash_and_without_one_the_hash_is_unchanged() {
        let plain = issued(&[item("Ana")]);
        let hashes: Vec<String> = plain
            .items
            .iter()
            .map(|item| item.item_sha256.clone())
            .collect();
        assert_eq!(
            plain.batch_sha256,
            batch_sha256(hashes.iter().map(String::as_str))
        );
        assert_eq!(plain.summary, None);

        let with = issued(&[
            summarized("Ana", &["Empresa: X", "Cadastrar Ana"]),
            item("Bia"),
        ]);
        let hashes: Vec<String> = with
            .items
            .iter()
            .map(|item| item.item_sha256.clone())
            .collect();
        let lines = vec![
            vec!["Empresa: X".to_string(), "Cadastrar Ana".to_string()],
            Vec::new(),
        ];
        assert_eq!(
            with.batch_sha256,
            batch_sha256_with_summary(&hashes, &lines)
        );
        assert_eq!(with.summary, Some(lines));
        let other = issued(&[
            summarized("Ana", &["Empresa: X", "Cadastrar Bia"]),
            item("Bia"),
        ]);
        assert_eq!(other.items[0].item_sha256, with.items[0].item_sha256);
        assert_ne!(other.batch_sha256, with.batch_sha256);
    }

    #[test]
    fn a_summary_has_at_most_40_lines_and_8_kib_per_item() {
        let lines = |count: usize, size: usize| vec!["x".repeat(size); count];
        let issue = |summary: Vec<String>| {
            AssistantConfirmation::issue(
                owner(),
                "tool",
                &[ItemInput {
                    summary: Some(summary),
                    ..item("Ana")
                }],
                false,
                &secret(),
                now(),
            )
        };
        assert!(issue(lines(40, 200)).is_ok());
        assert!(issue(lines(41, 1)).is_err());
        assert!(issue(lines(8, 1024)).is_ok());
        assert!(issue(lines(9, 1024)).is_err());
    }

    #[test]
    fn an_item_waits_for_the_approval_and_runs_once_approved() {
        let mut confirmation = approval(&[item("Ana")]);
        assert_eq!(confirmation.approval, Some(Approval::Required));
        assert_eq!(
            confirmation.approval_state(now()),
            Some(ApprovalState::Awaiting)
        );
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 0), now()),
            Err(Refusal::AwaitingApproval)
        );

        let (user, company) = (owner().user_id, owner().company_id);
        confirmation.decide(user, company, true, now()).unwrap();

        assert_eq!(confirmation.decided_at, Some(now()));
        assert_eq!(
            confirmation.approval_state(now()),
            Some(ApprovalState::Approved)
        );
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 0), now()),
            Ok(Claim::Run)
        );
        assert_eq!(
            confirmation.decide(user, company, false, now()),
            Err(DecisionRefusal::NotAwaiting)
        );
    }

    #[test]
    fn a_refused_confirmation_never_runs() {
        let mut confirmation = approval(&[item("Ana")]);
        let (user, company) = (owner().user_id, owner().company_id);
        confirmation.decide(user, company, false, now()).unwrap();

        assert_eq!(
            confirmation.approval_state(now()),
            Some(ApprovalState::Refused)
        );
        assert_eq!(
            confirmation.claim(owner(), &claim_of(&confirmation, 0), now()),
            Err(Refusal::Refused)
        );
        assert_eq!(
            confirmation.decide(user, company, true, now()),
            Err(DecisionRefusal::NotAwaiting)
        );
    }

    #[test]
    fn only_its_member_in_its_company_decides_and_never_after_it_expired() {
        let mut confirmation = approval(&[item("Ana")]);
        let (user, company) = (owner().user_id, owner().company_id);
        for (who, where_) in [(Uuid::now_v7(), company), (user, Uuid::now_v7())] {
            assert_eq!(
                confirmation.decide(who, where_, true, now()),
                Err(DecisionRefusal::NotFound)
            );
        }
        let later = now() + LIFETIME;
        assert_eq!(
            confirmation.approval_state(later),
            Some(ApprovalState::Expired)
        );
        assert_eq!(
            confirmation.decide(user, company, true, later),
            Err(DecisionRefusal::NotAwaiting)
        );
        let mut plain = issued(&[item("Ana")]);
        assert_eq!(plain.approval_state(now()), None);
        assert_eq!(
            plain.decide(user, company, true, now()),
            Err(DecisionRefusal::NotFound)
        );
        confirmation.items[0].state = ItemState::Done {
            status: 201,
            response: Value::Null,
        };
        confirmation.approval = Some(Approval::Approved);
        assert_eq!(
            confirmation.approval_state(now()),
            Some(ApprovalState::Used)
        );
    }

    #[test]
    fn the_summary_hash_matches_the_vector_shared_with_the_mcp_server() {
        let item = item_sha256("POST", "/invoices/issue", &json!({}));
        assert_eq!(
            item,
            "3077fae219f0433563ae441cda6b4235ac149ab43505583cb2961530cc2e1e4a"
        );
        let summary = vec![vec![
            "Emitir nota fiscal".to_string(),
            "Ambiente: produção. A nota tem valor fiscal.".to_string(),
        ]];
        assert_eq!(
            batch_sha256_with_summary(&[item], &summary),
            "6b13b31dbe3b33fb28dfd18d5902cfd3de4de73b70595cc7ca295fe9d7bd980d"
        );
    }
}
