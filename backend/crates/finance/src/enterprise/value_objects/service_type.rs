#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ServiceType {
    Cleaning,
    Drying,
}

text_enum!(ServiceType, "service_type", "Tipo de serviço inválido.", {
    Cleaning => "cleaning",
    Drying => "drying",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ServiceType);
}
