use sha1::{Digest, Sha1};
use uuid::{Builder, Uuid};

pub const PAYROLL_ADJUSTMENT_NAMESPACE: Uuid =
    Uuid::from_u128(0x7c1e_3f0a_9d42_4b6e_8a15_2f90_c3d7_e641);

fn v5(namespace: Uuid, name: &str) -> Uuid {
    let mut hasher = Sha1::new();
    hasher.update(namespace.as_bytes());
    hasher.update(name.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    Builder::from_sha1_bytes(bytes).into_uuid()
}

/// The `origin_id` of the 13th part of a monthly line (ADR 0017 E1-4): a UUIDv5 of the line id.
pub fn thirteenth_first_key(run_employee_id: Uuid) -> Uuid {
    v5(
        PAYROLL_ADJUSTMENT_NAMESPACE,
        &format!("{}:thirteenth_first", run_employee_id.hyphenated()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_a_pinned_rfc_4122_v5_uuid() {
        let line: Uuid = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5".parse().unwrap();

        let key = thirteenth_first_key(line);

        assert_eq!(key.to_string(), "35baa0bf-d4d6-5a27-9210-4c47a486b52c");
        assert_eq!(key.get_version_num(), 5);
        assert_ne!(key, line);
        assert_ne!(thirteenth_first_key(Uuid::now_v7()), key);
    }
}
