use std::fmt;

const DER_SEQUENCE: u8 = 0x30;

#[derive(Clone)]
pub struct TrustAnchors {
    roots: Vec<Vec<u8>>,
    intermediates: Vec<Vec<u8>>,
}

impl fmt::Debug for TrustAnchors {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TrustAnchors")
            .field("roots", &self.roots.len())
            .field("intermediates", &self.intermediates.len())
            .finish()
    }
}

fn copied(kind: &str, certificates: &[&[u8]]) -> Result<Vec<Vec<u8>>, String> {
    certificates
        .iter()
        .enumerate()
        .map(|(index, der)| match der.first() {
            Some(&DER_SEQUENCE) => Ok(der.to_vec()),
            _ => Err(format!("{kind} certificate {index} is not DER")),
        })
        .collect()
}

impl TrustAnchors {
    pub fn from_der(roots: &[&[u8]], intermediates: &[&[u8]]) -> Result<Self, String> {
        if roots.is_empty() {
            return Err("the trust anchors hold no root certificate".to_string());
        }
        Ok(Self {
            roots: copied("root", roots)?,
            intermediates: copied("intermediate", intermediates)?,
        })
    }

    #[cfg(any(test, feature = "nfe-testing"))]
    pub fn empty() -> Self {
        Self {
            roots: Vec::new(),
            intermediates: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    pub fn roots(&self) -> impl Iterator<Item = &[u8]> {
        self.roots.iter().map(Vec::as_slice)
    }

    pub fn intermediates(&self) -> impl Iterator<Item = &[u8]> {
        self.intermediates.iter().map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &[u8] = &[0x30, 0x82, 0x01, 0x0a];

    #[test]
    fn anchors_need_at_least_one_root() {
        assert!(TrustAnchors::from_der(&[], &[ROOT]).is_err());
        assert!(TrustAnchors::empty().is_empty());
    }

    #[test]
    fn keeps_the_certificates_it_is_handed() {
        let anchors = TrustAnchors::from_der(&[ROOT], &[ROOT, ROOT]).unwrap();

        assert!(!anchors.is_empty());
        assert_eq!(anchors.roots().collect::<Vec<_>>(), [ROOT]);
        assert_eq!(anchors.intermediates().count(), 2);
        assert_eq!(
            format!("{anchors:?}"),
            "TrustAnchors { roots: 1, intermediates: 2 }"
        );
    }

    #[test]
    fn refuses_what_is_not_der() {
        assert_eq!(
            TrustAnchors::from_der(&[b"-----BEGIN CERTIFICATE-----"], &[]).unwrap_err(),
            "root certificate 0 is not DER"
        );
        assert_eq!(
            TrustAnchors::from_der(&[ROOT], &[ROOT, b""]).unwrap_err(),
            "intermediate certificate 1 is not DER"
        );
    }
}
