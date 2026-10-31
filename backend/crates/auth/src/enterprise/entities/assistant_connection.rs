use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::enterprise::value_objects::assistant_scope::AssistantScope;
use crate::enterprise::value_objects::secret::{Secret, SecretHash};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Access,
    Refresh,
}

impl TokenKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "access" => Some(Self::Access),
            "refresh" => Some(Self::Refresh),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Access => "access",
            Self::Refresh => "refresh",
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self {
            Self::Access => "sca_",
            Self::Refresh => "scr_",
        }
    }

    pub fn lifetime(&self) -> TimeDelta {
        match self {
            Self::Access => TimeDelta::hours(1),
            Self::Refresh => TimeDelta::days(30),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantToken {
    pub id: Uuid,
    pub connection_id: Uuid,
    pub kind: TokenKind,
    pub token_hash: SecretHash,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub spent_at: Option<DateTime<Utc>>,
}

impl AssistantToken {
    pub fn issue(
        connection_id: Uuid,
        kind: TokenKind,
        secret: &Secret,
        now: DateTime<Utc>,
    ) -> (String, Self) {
        let token = format!("{}{}", kind.prefix(), secret.as_str());
        let issued = Self {
            id: Uuid::now_v7(),
            connection_id,
            kind,
            token_hash: SecretHash::of(&token),
            created_at: now,
            expires_at: now + kind.lifetime(),
            spent_at: None,
        };
        (token, issued)
    }

    pub fn is_live(&self, now: DateTime<Utc>) -> bool {
        self.spent_at.is_none() && now < self.expires_at
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeReason {
    Member,
    Owner,
    Assistant,
    OauthRevoke,
    TokenReuse,
    MemberOrCompany,
    UserRemoved,
    NoCompany,
    Replaced,
}

impl RevokeReason {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "member" => Some(Self::Member),
            "owner" => Some(Self::Owner),
            "assistant" => Some(Self::Assistant),
            "oauth_revoke" => Some(Self::OauthRevoke),
            "token_reuse" => Some(Self::TokenReuse),
            "member_or_company" => Some(Self::MemberOrCompany),
            "user_removed" => Some(Self::UserRemoved),
            "no_company" => Some(Self::NoCompany),
            "replaced" => Some(Self::Replaced),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Owner => "owner",
            Self::Assistant => "assistant",
            Self::OauthRevoke => "oauth_revoke",
            Self::TokenReuse => "token_reuse",
            Self::MemberOrCompany => "member_or_company",
            Self::UserRemoved => "user_removed",
            Self::NoCompany => "no_company",
            Self::Replaced => "replaced",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanyRemovalReason {
    Member,
    Owner,
    MembershipLost,
    CompanyDisabled,
    CompanyRemoved,
}

impl CompanyRemovalReason {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "member" => Some(Self::Member),
            "owner" => Some(Self::Owner),
            "membership_lost" => Some(Self::MembershipLost),
            "company_disabled" => Some(Self::CompanyDisabled),
            "company_removed" => Some(Self::CompanyRemoved),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Owner => "owner",
            Self::MembershipLost => "membership_lost",
            Self::CompanyDisabled => "company_disabled",
            Self::CompanyRemoved => "company_removed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanyRemoval {
    NotActive,
    Removed,
    ConnectionRevoked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionCompany {
    pub id: Uuid,
    pub company_id: Uuid,
    pub scope: AssistantScope,
    pub added_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub removed_at: Option<DateTime<Utc>>,
    pub removed_by: Option<Uuid>,
    pub removed_reason: Option<CompanyRemovalReason>,
}

impl ConnectionCompany {
    pub fn new(company_id: Uuid, scope: AssistantScope, now: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            scope,
            added_at: now,
            last_used_at: None,
            removed_at: None,
            removed_by: None,
            removed_reason: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.removed_at.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantConnection {
    pub id: Uuid,
    pub user_id: Uuid,
    pub client_id: String,
    pub client_name: String,
    pub redirect_uri: Option<String>,
    pub resource: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub last_refreshed_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub revoked_reason: Option<RevokeReason>,
    pub companies: Vec<ConnectionCompany>,
}

impl AssistantConnection {
    pub fn is_revoked(&self) -> bool {
        self.revoked_at.is_some()
    }

    pub fn active_companies(&self) -> impl Iterator<Item = &ConnectionCompany> {
        self.companies
            .iter()
            .filter(|company| !self.is_revoked() && company.is_active())
    }

    pub fn active_company(&self, company_id: Uuid) -> Option<&ConnectionCompany> {
        self.active_companies()
            .find(|company| company.company_id == company_id)
    }

    pub fn mirror(&self) -> Option<&ConnectionCompany> {
        self.active_companies()
            .min_by_key(|company| (company.added_at, company.id))
    }

    pub fn shared_scope(&self) -> Option<AssistantScope> {
        let mut scopes = self.active_companies().map(|company| company.scope);
        let first = scopes.next()?;
        scopes.all(|scope| scope == first).then_some(first)
    }

    pub fn replaces(&self, previous: &AssistantConnection) -> bool {
        self.id != previous.id
            && !previous.is_revoked()
            && self.user_id == previous.user_id
            && self.client_id == previous.client_id
            && self.resource == previous.resource
            && self.redirect_uri.is_some()
            && self.redirect_uri == previous.redirect_uri
    }

    pub fn revoke(&mut self, reason: RevokeReason, now: DateTime<Utc>) -> bool {
        if self.is_revoked() {
            return false;
        }
        self.revoked_at = Some(now);
        self.revoked_reason = Some(reason);
        true
    }

    pub fn remove_company(
        &mut self,
        row_id: Uuid,
        only_company: Option<Uuid>,
        reason: CompanyRemovalReason,
        removed_by: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> CompanyRemoval {
        if self.is_revoked() {
            return CompanyRemoval::NotActive;
        }
        let Some(row) = self.companies.iter_mut().find(|company| {
            company.id == row_id
                && company.is_active()
                && only_company.is_none_or(|id| id == company.company_id)
        }) else {
            return CompanyRemoval::NotActive;
        };
        row.removed_at = Some(now);
        row.removed_by = removed_by;
        row.removed_reason = Some(reason);
        if self.active_companies().next().is_some() {
            return CompanyRemoval::Removed;
        }
        self.revoke(RevokeReason::NoCompany, now);
        CompanyRemoval::ConnectionRevoked
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn secret() -> Secret {
        Secret::generate(|bytes| {
            bytes.fill(9);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    #[test]
    fn an_access_token_is_prefixed_and_lives_one_hour() {
        let now = Utc::now();

        let (token, issued) =
            AssistantToken::issue(Uuid::now_v7(), TokenKind::Access, &secret(), now);

        assert!(token.starts_with("sca_"));
        assert_eq!(issued.expires_at, now + TimeDelta::hours(1));
        assert!(issued.token_hash.matches(&token));
        assert!(!issued.token_hash.matches(secret().as_str()));
    }

    #[test]
    fn a_refresh_token_is_prefixed_and_lives_thirty_days() {
        let now = Utc::now();

        let (token, issued) =
            AssistantToken::issue(Uuid::now_v7(), TokenKind::Refresh, &secret(), now);

        assert!(token.starts_with("scr_"));
        assert_eq!(issued.expires_at, now + TimeDelta::days(30));
    }

    #[test]
    fn a_token_is_live_until_spent_or_expired() {
        let now = Utc::now();
        let (_, mut issued) =
            AssistantToken::issue(Uuid::now_v7(), TokenKind::Refresh, &secret(), now);

        assert!(issued.is_live(now));
        assert!(!issued.is_live(issued.expires_at));
        issued.spent_at = Some(now);
        assert!(!issued.is_live(now));
    }

    fn connection(scopes: &[AssistantScope]) -> AssistantConnection {
        let now = Utc::now();
        AssistantConnection {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            client_id: "https://claude.ai/oauth/mcp-oauth-client-metadata".to_string(),
            client_name: "Claude".to_string(),
            redirect_uri: Some("https://claude.ai/api/mcp/auth_callback".to_string()),
            resource: "https://mcp.example.com/mcp".to_string(),
            created_at: now,
            last_used_at: None,
            last_refreshed_at: None,
            revoked_at: None,
            revoked_reason: None,
            companies: scopes
                .iter()
                .map(|scope| ConnectionCompany::new(Uuid::now_v7(), *scope, now))
                .collect(),
        }
    }

    #[test]
    fn removing_a_company_keeps_the_others_and_moves_the_mirror() {
        let mut connection = connection(&[AssistantScope::Full, AssistantScope::Read]);
        let (first, second) = (
            connection.companies[0].clone(),
            connection.companies[1].clone(),
        );
        assert_eq!(connection.mirror(), Some(&first));

        let removal = connection.remove_company(
            first.id,
            None,
            CompanyRemovalReason::Member,
            Some(connection.user_id),
            Utc::now(),
        );

        assert_eq!(removal, CompanyRemoval::Removed);
        assert!(!connection.is_revoked());
        assert_eq!(connection.mirror(), Some(&second));
        assert!(connection.active_company(first.company_id).is_none());
        assert_eq!(connection.shared_scope(), Some(AssistantScope::Read));
    }

    #[test]
    fn removing_the_last_company_revokes_the_connection_once() {
        let mut connection = connection(&[AssistantScope::Read]);
        let row = connection.companies[0].id;

        let first = connection.remove_company(
            row,
            None,
            CompanyRemovalReason::MembershipLost,
            None,
            Utc::now(),
        );
        let again = connection.remove_company(
            row,
            None,
            CompanyRemovalReason::MembershipLost,
            None,
            Utc::now(),
        );

        assert_eq!(first, CompanyRemoval::ConnectionRevoked);
        assert_eq!(again, CompanyRemoval::NotActive);
        assert_eq!(connection.revoked_reason, Some(RevokeReason::NoCompany));
        assert_eq!(connection.mirror(), None);
    }

    #[test]
    fn an_owner_removes_only_the_row_of_his_company() {
        let mut connection = connection(&[AssistantScope::Full, AssistantScope::Read]);
        let (mine, theirs) = (
            connection.companies[0].clone(),
            connection.companies[1].clone(),
        );

        let refused = connection.remove_company(
            theirs.id,
            Some(mine.company_id),
            CompanyRemovalReason::Owner,
            None,
            Utc::now(),
        );

        assert_eq!(refused, CompanyRemoval::NotActive);
        assert!(connection.active_company(theirs.company_id).is_some());
        assert_eq!(connection.shared_scope(), None);
    }

    #[test]
    fn replaces_only_the_same_member_client_redirect_and_resource() {
        let previous = connection(&[AssistantScope::Read]);
        let next = AssistantConnection {
            id: Uuid::now_v7(),
            ..previous.clone()
        };
        let other_redirect = AssistantConnection {
            redirect_uri: Some("http://localhost:3118/callback".to_string()),
            ..next.clone()
        };
        let unknown_redirect = AssistantConnection {
            redirect_uri: None,
            ..previous.clone()
        };

        assert!(next.replaces(&previous));
        assert!(!previous.replaces(&previous));
        assert!(!other_redirect.replaces(&previous));
        assert!(!next.replaces(&unknown_redirect));
    }

    #[test]
    fn reasons_round_trip_through_their_text() {
        for reason in [
            RevokeReason::Member,
            RevokeReason::Owner,
            RevokeReason::Assistant,
            RevokeReason::OauthRevoke,
            RevokeReason::TokenReuse,
            RevokeReason::MemberOrCompany,
            RevokeReason::UserRemoved,
            RevokeReason::NoCompany,
            RevokeReason::Replaced,
        ] {
            assert_eq!(RevokeReason::parse(reason.as_str()), Some(reason));
        }
        for reason in [
            CompanyRemovalReason::Member,
            CompanyRemovalReason::Owner,
            CompanyRemovalReason::MembershipLost,
            CompanyRemovalReason::CompanyDisabled,
            CompanyRemovalReason::CompanyRemoved,
        ] {
            assert_eq!(CompanyRemovalReason::parse(reason.as_str()), Some(reason));
        }
        assert_eq!(RevokeReason::parse("other"), None);
    }

    #[test]
    fn kinds_round_trip_through_their_text() {
        for kind in [TokenKind::Access, TokenKind::Refresh] {
            assert_eq!(TokenKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(TokenKind::parse("other"), None);
    }
}
