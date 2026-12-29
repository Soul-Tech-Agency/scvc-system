/// Whether a purchase has the producer's fiscal note, issued or to be issued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProducerNote {
    WithNote,
    WithoutNote,
}

text_enum!(ProducerNote, "producer_note", "Resposta sobre a nota do produtor inválida.", {
    WithNote => "with_note",
    WithoutNote => "without_note",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ProducerNote);
}
