const SHA256_LENGTH: usize = 64;
const INSTALLER_SUFFIX: &str = "-setup.exe";
const MAX_VERSION_PART: usize = 9;
const MAX_FILE_LENGTH: usize = 200;
const MAX_URL_LENGTH: usize = 2048;
const ASSETS_SEGMENT: &str = "download";
const TAG_PREFIX: &str = "scale-app-v";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleProgramRelease {
    version: String,
    file: String,
    url: String,
    sha256: String,
}

impl ScaleProgramRelease {
    pub fn new(
        base_url: &str,
        version: &str,
        file: &str,
        url: &str,
        sha256: &str,
    ) -> Result<Self, &'static str> {
        if !is_version(version) {
            return Err("version is not X.Y.Z");
        }
        if !is_sha256(sha256) {
            return Err("sha256 is not 64 lowercase hex characters");
        }
        if !is_installer(file) {
            return Err("file is not an installer name ending in -setup.exe");
        }
        let segments = path_under(base_url, url).ok_or("url is not under the base URL")?;
        let tag = format!("{TAG_PREFIX}{version}");
        match segments.as_slice() {
            [assets, release, last] if *assets == ASSETS_SEGMENT && *release == tag => {
                if *last != file {
                    return Err("file is not the last segment of url");
                }
            }
            _ => return Err("url is not the base URL + /download/scale-app-v<version>/<file>"),
        }
        Ok(Self {
            version: version.to_string(),
            file: file.to_string(),
            url: url.to_string(),
            sha256: sha256.to_string(),
        })
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn file(&self) -> &str {
        &self.file
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}

fn is_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= MAX_VERSION_PART
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0'))
        })
}

fn is_sha256(sha256: &str) -> bool {
    sha256.len() == SHA256_LENGTH
        && sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_installer(file: &str) -> bool {
    file.len() > INSTALLER_SUFFIX.len()
        && file.len() <= MAX_FILE_LENGTH
        && file.ends_with(INSTALLER_SUFFIX)
        && is_segment(file)
}

fn is_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'~'))
}

fn path_under<'a>(base_url: &str, url: &'a str) -> Option<Vec<&'a str>> {
    if base_url.is_empty() || base_url.ends_with('/') || url.len() > MAX_URL_LENGTH {
        return None;
    }
    let rest = url.strip_prefix(base_url)?.strip_prefix('/')?;
    let segments: Vec<&str> = rest.split('/').collect();
    segments
        .iter()
        .all(|segment| is_segment(segment))
        .then_some(segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://github.com/LvDias/scvc-balanca-releases/releases";
    const FILE: &str = "scvc-balanca_1.2.0_x64-setup.exe";
    const URL: &str = "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe";
    const SHA256: &str = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
    const NOT_THE_ASSET: &str = "url is not the base URL + /download/scale-app-v<version>/<file>";

    fn release(version: &str, file: &str, url: &str, sha256: &str) -> Result<(), &'static str> {
        ScaleProgramRelease::new(BASE, version, file, url, sha256).map(|_| ())
    }

    fn asset_of(version: &str) -> String {
        format!("{BASE}/download/scale-app-v{version}/{FILE}")
    }

    #[test]
    fn a_release_asset_of_its_tag_keeps_its_fields() {
        let release = ScaleProgramRelease::new(BASE, "1.2.0", FILE, URL, SHA256).unwrap();

        assert_eq!(release.version(), "1.2.0");
        assert_eq!(release.file(), FILE);
        assert_eq!(release.url(), URL);
        assert_eq!(release.sha256(), SHA256);
    }

    #[test]
    fn the_version_is_three_numbers() {
        for version in ["10.0.12", "0.0.1"] {
            assert_eq!(
                release(version, FILE, &asset_of(version), SHA256),
                Ok(()),
                "{version}"
            );
        }
        for version in [
            "",
            "1.2",
            "1.2.0.1",
            "v1.2.0",
            "1.2.0-beta",
            "01.2.0",
            "1..0",
            "1.2.x",
            " 1.2.0",
            "1234567890.0.0",
        ] {
            assert_eq!(
                release(version, FILE, &asset_of(version), SHA256),
                Err("version is not X.Y.Z"),
                "{version}"
            );
        }
    }

    #[test]
    fn the_sha256_is_64_lowercase_hex_characters() {
        let upper = SHA256.to_uppercase();
        let short = &SHA256[..63];
        let long = format!("{SHA256}0");
        let not_hex = format!("{}g", &SHA256[..63]);
        for sha256 in [upper.as_str(), short, long.as_str(), not_hex.as_str(), ""] {
            assert_eq!(
                release("1.2.0", FILE, URL, sha256),
                Err("sha256 is not 64 lowercase hex characters"),
                "{sha256}"
            );
        }
    }

    #[test]
    fn the_file_is_an_installer_and_the_last_segment_of_the_url() {
        for file in [
            "scvc-balanca_1.2.0_x64.msi",
            "-setup.exe",
            "a/b-setup.exe",
            "a b-setup.exe",
            "a%2F-setup.exe",
        ] {
            assert_eq!(
                release("1.2.0", file, URL, SHA256),
                Err("file is not an installer name ending in -setup.exe"),
                "{file}"
            );
        }
        assert_eq!(
            release("1.2.0", "other_1.2.0_x64-setup.exe", URL, SHA256),
            Err("file is not the last segment of url")
        );
    }

    #[test]
    fn the_url_is_on_the_base_urls_host_and_path() {
        let refused = [
            "http://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://evil.example.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com.evil.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com@evil.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com:8443/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com/LvDias/scvc-balanca-releases/releases-evil/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com/Other/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/../scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com/LvDias/scvc-balanca-releases/releases/download/./scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com/LvDias/scvc-balanca-releases/releases//download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com/LvDias/scvc-balanca-releases/releases/download/%2e%2e/scvc-balanca_1.2.0_x64-setup.exe",
            "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe?x=1",
            "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe#x",
            "https://github.com/LvDias/scvc-balanca-releases/releases\\download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "javascript:alert(1)//scvc-balanca_1.2.0_x64-setup.exe",
            "/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "",
        ];
        for url in refused {
            assert_eq!(
                release("1.2.0", FILE, url, SHA256),
                Err("url is not under the base URL"),
                "{url}"
            );
        }
        let long = format!("{BASE}/download/{}/{FILE}", "a".repeat(MAX_URL_LENGTH));
        assert_eq!(
            release("1.2.0", FILE, &long, SHA256),
            Err("url is not under the base URL")
        );
    }

    #[test]
    fn the_url_is_the_asset_of_the_versions_tag_never_latest() {
        let refused = [
            format!("{BASE}/latest/download/{FILE}"),
            format!("{BASE}/download/scale-app-v1.1.0/{FILE}"),
            format!("{BASE}/download/scale-app-v1.2.0-beta/{FILE}"),
            format!("{BASE}/download/v1.2.0/{FILE}"),
            format!("{BASE}/download/1.2.0/{FILE}"),
            format!("{BASE}/tag/scale-app-v1.2.0/{FILE}"),
            format!("{BASE}/download/scale-app-v1.2.0/extra/{FILE}"),
            format!("{BASE}/scale-app-v1.2.0/{FILE}"),
            format!("{BASE}/{FILE}"),
        ];
        for url in refused {
            assert_eq!(
                release("1.2.0", FILE, &url, SHA256),
                Err(NOT_THE_ASSET),
                "{url}"
            );
        }
    }

    #[test]
    fn an_empty_base_or_one_with_a_trailing_slash_accepts_nothing() {
        for base in [
            "",
            "https://github.com/LvDias/scvc-balanca-releases/releases/",
        ] {
            assert_eq!(
                ScaleProgramRelease::new(base, "1.2.0", FILE, URL, SHA256),
                Err("url is not under the base URL"),
                "{base}"
            );
        }
    }

    #[test]
    fn a_base_without_a_path_accepts_the_asset_on_its_host() {
        assert!(
            ScaleProgramRelease::new(
                "https://github.com",
                "1.2.0",
                FILE,
                &format!("https://github.com/download/scale-app-v1.2.0/{FILE}"),
                SHA256,
            )
            .is_ok()
        );
    }
}
