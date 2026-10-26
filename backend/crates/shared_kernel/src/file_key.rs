use uuid::Uuid;

fn is_module(segment: &str) -> bool {
    segment.starts_with(|character: char| character.is_ascii_lowercase())
        && segment
            .chars()
            .all(|character| character.is_ascii_lowercase() || character == '_')
}

fn is_id(segment: &str) -> bool {
    Uuid::parse_str(segment).is_ok_and(|id| id.hyphenated().to_string() == segment)
}

#[cfg(feature = "export")]
pub(crate) fn is_company_file_key(key: &str) -> bool {
    matches!(
        key.split('/').collect::<Vec<_>>()[..],
        [module, company_id, file_id] if is_module(module) && is_id(company_id) && is_id(file_id)
    )
}

#[cfg(feature = "storage")]
pub(crate) fn is_company_folder(prefix: &str) -> bool {
    matches!(
        prefix.split('/').collect::<Vec<_>>()[..],
        [module, company_id, ""] if is_module(module) && is_id(company_id)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPANY: &str = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";
    const FILE: &str = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b6";

    #[cfg(feature = "export")]
    #[test]
    fn a_company_file_key_is_the_module_the_company_and_the_file() {
        assert!(is_company_file_key(&format!("tasks/{COMPANY}/{FILE}")));
        assert!(is_company_file_key(&format!(
            "data_export/{COMPANY}/{FILE}"
        )));
    }

    #[cfg(feature = "export")]
    #[test]
    fn rejects_any_other_key() {
        for key in [
            String::new(),
            format!("tasks/{COMPANY}"),
            format!("tasks/{COMPANY}/{FILE}/"),
            format!("/tasks/{COMPANY}/{FILE}"),
            format!("tasks/{COMPANY}/{FILE}.preview"),
            format!("tasks/{COMPANY}/../{FILE}"),
            format!("tasks/{COMPANY}//{FILE}"),
            format!("Tasks/{COMPANY}/{FILE}"),
            format!("company-exports/{COMPANY}/{FILE}"),
            format!("tasks/{}/{FILE}", COMPANY.to_uppercase()),
            format!("tasks/{}/{FILE}", COMPANY.replace('-', "")),
            format!("tasks/{COMPANY}/foto.jpg"),
        ] {
            assert!(!is_company_file_key(&key), "{key}");
        }
    }

    #[cfg(feature = "storage")]
    #[test]
    fn a_company_folder_is_the_module_and_the_company_with_a_trailing_slash() {
        assert!(is_company_folder(&format!("tasks/{COMPANY}/")));
        for prefix in [
            String::new(),
            "/".to_string(),
            "tasks/".to_string(),
            "tasks".to_string(),
            format!("tasks/{COMPANY}"),
            format!("tasks/{}", &COMPANY[..8]),
            format!("tasks/{COMPANY}/{FILE}"),
            format!("tasks/{COMPANY}//"),
            format!("../{COMPANY}/"),
        ] {
            assert!(!is_company_folder(&prefix), "{prefix}");
        }
    }
}
