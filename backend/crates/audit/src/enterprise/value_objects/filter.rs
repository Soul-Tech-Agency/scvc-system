use shared_kernel::DomainError;

pub const MAX_TEXT: usize = 200;

pub fn text(field: &'static str, value: Option<&str>) -> Result<Option<String>, DomainError> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let label = label(field);
    if value.chars().any(char::is_control) {
        return Err(DomainError::Invalid {
            field,
            message: format!("{label} tem caracteres inválidos."),
        });
    }
    if value.chars().count() > MAX_TEXT {
        return Err(DomainError::Invalid {
            field,
            message: format!("{label} deve ter no máximo {MAX_TEXT} caracteres."),
        });
    }
    Ok(Some(value.to_string()))
}

pub fn method(value: Option<&str>) -> Result<Option<String>, DomainError> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.len() > 16 || !value.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Err(DomainError::Invalid {
            field: "method",
            message: "Informe um método HTTP válido, como GET ou POST.".to_string(),
        });
    }
    Ok(Some(value.to_ascii_uppercase()))
}

pub fn status(value: Option<u16>) -> Result<Option<i16>, DomainError> {
    value
        .map(|status| {
            (100..=599)
                .contains(&status)
                .then(|| i16::try_from(status).ok())
                .flatten()
                .ok_or_else(|| DomainError::Invalid {
                    field: "status",
                    message: "Informe um código de resposta HTTP entre 100 e 599.".to_string(),
                })
        })
        .transpose()
}

fn label(field: &str) -> &'static str {
    match field {
        "action" => "O filtro de ação",
        "entity" => "O filtro de registro",
        "route" => "O filtro de rota",
        _ => "O filtro",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid_field(result: Result<impl std::fmt::Debug, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_missing_or_blank_text_is_no_filter() {
        assert_eq!(text("action", None).unwrap(), None);
        assert_eq!(text("action", Some("   ")).unwrap(), None);
    }

    #[test]
    fn a_text_is_trimmed() {
        assert_eq!(
            text("action", Some("  party.partner.update ")).unwrap(),
            Some("party.partner.update".to_string())
        );
    }

    #[test]
    fn a_text_takes_up_to_two_hundred_characters() {
        assert!(text("route", Some(&"a".repeat(200))).unwrap().is_some());
        assert_eq!(
            invalid_field(text("route", Some(&"a".repeat(201)))),
            "route"
        );
    }

    #[test]
    fn a_text_with_a_control_character_is_invalid_on_its_field() {
        assert_eq!(
            invalid_field(text("entity", Some("partner\u{0}"))),
            "entity"
        );
        let error = text("action", Some("a\nb")).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid action: O filtro de ação tem caracteres inválidos."
        );
    }

    #[test]
    fn a_method_is_uppercased() {
        assert_eq!(method(Some("get")).unwrap(), Some("GET".to_string()));
        assert_eq!(method(Some(" ")).unwrap(), None);
        assert_eq!(method(None).unwrap(), None);
    }

    #[test]
    fn a_method_has_only_letters() {
        for value in ["GET /", "P0ST", "PATCHPATCHPATCHPATCH"] {
            assert_eq!(invalid_field(method(Some(value))), "method");
        }
    }

    #[test]
    fn a_status_is_an_http_status_code() {
        assert_eq!(status(None).unwrap(), None);
        assert_eq!(status(Some(100)).unwrap(), Some(100));
        assert_eq!(status(Some(599)).unwrap(), Some(599));
        for value in [0, 99, 600, 999] {
            assert_eq!(invalid_field(status(Some(value))), "status");
        }
    }
}
