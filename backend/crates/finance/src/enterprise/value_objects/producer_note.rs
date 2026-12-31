/// Whether a purchase has the producer's fiscal note. A `WithNote` saved before `NoteToCome`
/// existed may also be a note still to come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProducerNote {
    WithNote,
    NoteToCome,
    WithoutNote,
}

text_enum!(ProducerNote, "producer_note", "Resposta sobre a nota do produtor inválida.", {
    WithNote => "with_note",
    NoteToCome => "note_to_come",
    WithoutNote => "without_note",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ProducerNote);
}
