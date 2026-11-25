use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::camera_stream::{CameraStatus, CameraStream, LastRejection};
use crate::enterprise::value_objects::publish_secret::{PublishSecret, PublishSecretHash};

pub const MAX_NAME_LENGTH: usize = 100;
pub const MAX_LOCATION_LENGTH: usize = 100;
pub const DEFAULT_RETENTION_DAYS: i16 = 7;
const RETENTION_DAYS: std::ops::RangeInclusive<i64> = 1..=30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Camera {
    id: Uuid,
    company_id: Uuid,
    name: String,
    location: Option<String>,
    retention_days: i16,
    publish_secret_hash: PublishSecretHash,
    secret_rotated_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    stream: CameraStream,
}

pub struct CameraRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub location: Option<String>,
    pub retention_days: i16,
    pub publish_secret_hash: PublishSecretHash,
    pub secret_rotated_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub stream: CameraStream,
}

impl Camera {
    pub fn new(
        company_id: Uuid,
        name: &str,
        location: Option<&str>,
        retention_days: Option<i64>,
        secret: &PublishSecret,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: required_name(name)?,
            location: optional_location(location)?,
            retention_days: retention_days.map_or(Ok(DEFAULT_RETENTION_DAYS), retention)?,
            publish_secret_hash: secret.hash(),
            secret_rotated_at: now,
            created_at: now,
            deleted_at: None,
            stream: CameraStream::default(),
        })
    }

    pub fn restore(record: CameraRecord) -> Result<Self, DomainError> {
        let camera = Self {
            id: record.id,
            company_id: record.company_id,
            name: required_name(&record.name)?,
            location: optional_location(record.location.as_deref())?,
            retention_days: retention(i64::from(record.retention_days))?,
            publish_secret_hash: record.publish_secret_hash,
            secret_rotated_at: record.secret_rotated_at,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            stream: record.stream,
        };
        Ok(camera)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn location(&self) -> Option<&str> {
        self.location.as_deref()
    }

    pub fn retention_days(&self) -> i16 {
        self.retention_days
    }

    pub fn publish_secret_hash(&self) -> &PublishSecretHash {
        &self.publish_secret_hash
    }

    pub fn secret_rotated_at(&self) -> DateTime<Utc> {
        self.secret_rotated_at
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn status(&self) -> CameraStatus {
        self.stream.status()
    }

    pub fn audio_detected(&self) -> bool {
        self.stream.audio_detected()
    }

    pub fn last_rejection(&self) -> Option<&LastRejection> {
        self.stream.last_rejection()
    }

    #[cfg(test)]
    pub fn credential_matches(&self, presented: &str) -> bool {
        self.publish_secret_hash.matches(presented)
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = required_name(name)?;
        Ok(())
    }

    pub fn relocate(&mut self, location: Option<&str>) -> Result<(), DomainError> {
        self.location = optional_location(location)?;
        Ok(())
    }

    pub fn keep_recordings_for(&mut self, days: i64) -> Result<(), DomainError> {
        self.retention_days = retention(days)?;
        Ok(())
    }

    pub fn rotate_key(&mut self, secret: &PublishSecret, now: DateTime<Utc>) {
        self.publish_secret_hash = secret.hash();
        self.secret_rotated_at = now;
    }

    pub fn remove(&mut self, now: DateTime<Utc>) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(now);
        }
    }
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn required_name(input: &str) -> Result<String, DomainError> {
    let name = input.trim();
    if name.is_empty() {
        return Err(invalid("name", "Informe o nome da câmera."));
    }
    if name.chars().any(char::is_control) {
        return Err(invalid("name", "O nome tem caracteres inválidos."));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(invalid("name", "O nome pode ter até 100 caracteres."));
    }
    Ok(name.to_string())
}

fn optional_location(input: Option<&str>) -> Result<Option<String>, DomainError> {
    let Some(location) = input.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if location.chars().any(char::is_control) {
        return Err(invalid("location", "O local tem caracteres inválidos."));
    }
    if location.chars().count() > MAX_LOCATION_LENGTH {
        return Err(invalid("location", "O local pode ter até 100 caracteres."));
    }
    Ok(Some(location.to_string()))
}

fn retention(days: i64) -> Result<i16, DomainError> {
    if !RETENTION_DAYS.contains(&days) {
        return Err(invalid(
            "retention_days",
            "A retenção deve ser de 1 a 30 dias.",
        ));
    }
    i16::try_from(days)
        .map_err(|_| invalid("retention_days", "A retenção deve ser de 1 a 30 dias."))
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn secret(byte: u8) -> PublishSecret {
        PublishSecret::generate(|bytes| {
            bytes.fill(byte);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    fn camera(
        name: &str,
        location: Option<&str>,
        retention: Option<i64>,
    ) -> Result<Camera, DomainError> {
        Camera::new(
            Uuid::now_v7(),
            name,
            location,
            retention,
            &secret(1),
            shared_kernel::now(),
        )
    }

    fn field_of(result: Result<Camera, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_new_camera_trims_its_texts_and_keeps_7_days_by_default() {
        let now = shared_kernel::now();
        let camera = Camera::new(
            Uuid::now_v7(),
            "  Portaria ",
            Some(" Silo 2 "),
            None,
            &secret(1),
            now,
        )
        .unwrap();

        assert_eq!(camera.name(), "Portaria");
        assert_eq!(camera.location(), Some("Silo 2"));
        assert_eq!(camera.retention_days(), 7);
        assert_eq!(camera.secret_rotated_at(), now);
        assert_eq!(camera.created_at(), now);
        assert!(!camera.is_removed());
        assert!(camera.credential_matches(secret(1).as_str()));
    }

    #[test]
    fn a_blank_location_is_none() {
        assert_eq!(
            camera("Portaria", Some("   "), None).unwrap().location(),
            None
        );
    }

    #[test]
    fn rejects_a_blank_name_a_control_character_and_more_than_100_characters() {
        assert_eq!(field_of(camera("  ", None, None)), "name");
        assert_eq!(field_of(camera("Port\u{7}aria", None, None)), "name");
        assert_eq!(field_of(camera(&"a".repeat(101), None, None)), "name");
        assert!(camera(&"ã".repeat(100), None, None).is_ok());
    }

    #[test]
    fn rejects_a_location_over_100_characters() {
        assert_eq!(
            field_of(camera("Portaria", Some(&"b".repeat(101)), None)),
            "location"
        );
        assert!(camera("Portaria", Some(&"b".repeat(100)), None).is_ok());
    }

    #[test]
    fn rejects_a_control_character_in_the_location() {
        assert_eq!(
            field_of(camera("Portaria", Some("Silo\u{0}2"), None)),
            "location"
        );
        assert_eq!(
            field_of(camera("Portaria", Some("Silo\n2"), None)),
            "location"
        );
    }

    #[test]
    fn retention_is_from_1_to_30_days() {
        for days in [0, 31, -1, i64::MAX] {
            assert_eq!(
                field_of(camera("Portaria", None, Some(days))),
                "retention_days"
            );
        }
        assert_eq!(
            camera("Portaria", None, Some(1)).unwrap().retention_days(),
            1
        );
        assert_eq!(
            camera("Portaria", None, Some(30)).unwrap().retention_days(),
            30
        );
    }

    #[test]
    fn rotating_the_key_replaces_the_hash_and_the_rotation_time() {
        let mut camera = camera("Portaria", None, None).unwrap();
        let later = camera.created_at() + chrono::TimeDelta::minutes(5);

        camera.rotate_key(&secret(2), later);

        assert!(!camera.credential_matches(secret(1).as_str()));
        assert!(camera.credential_matches(secret(2).as_str()));
        assert_eq!(camera.secret_rotated_at(), later);
    }

    #[test]
    fn removing_keeps_the_first_removal_time() {
        let mut camera = camera("Portaria", None, None).unwrap();
        let first = shared_kernel::now();

        camera.remove(first);
        camera.remove(first + chrono::TimeDelta::hours(1));

        assert_eq!(camera.deleted_at(), Some(first));
    }
}
