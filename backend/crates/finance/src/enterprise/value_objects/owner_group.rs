#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OwnerGroup {
    House,
    ThirdParty,
}

text_enum!(OwnerGroup, "group", "Grupo inválido.", {
    House => "house",
    ThirdParty => "third_party",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(OwnerGroup);
}
