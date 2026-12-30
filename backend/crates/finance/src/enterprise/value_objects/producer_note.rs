/// Whether a purchase has the producer's fiscal note, issued or to be issued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProducerNote {
    WithNote,
    /// Read here; the next release writes it.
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
