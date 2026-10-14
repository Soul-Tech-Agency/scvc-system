pub mod company;
pub mod member;
pub mod partner;
pub mod user;

use shared_kernel::DomainError;

fn required_name(input: &str) -> Result<String, DomainError> {
    let name = input.trim();
    if name.is_empty() {
        return Err(DomainError::Invalid {
            field: "name",
            message: "Informe o nome.".to_string(),
        });
    }
    Ok(name.to_string())
}
