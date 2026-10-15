#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FreightMethod {
    PerKm,
    PerTon,
    PerHour,
    Fixed,
}

text_enum!(FreightMethod, "method", "Forma de cálculo do frete inválida.", {
    PerKm => "per_km",
    PerTon => "per_ton",
    PerHour => "per_hour",
    Fixed => "fixed",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(FreightMethod);
}
