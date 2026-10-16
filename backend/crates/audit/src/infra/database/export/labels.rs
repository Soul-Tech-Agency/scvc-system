use crate::enterprise::value_objects::actor_kind::ActorKind;

pub fn actor_kind(kind: ActorKind) -> &'static str {
    match kind {
        ActorKind::User => "Pessoa",
        ActorKind::Integration => "Chave de integração",
        ActorKind::System => "Sistema",
        ActorKind::Anonymous => "Sem login",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_users_read() {
        let words: Vec<&str> = ActorKind::ALL.iter().copied().map(actor_kind).collect();

        assert_eq!(
            words,
            ["Pessoa", "Chave de integração", "Sistema", "Sem login"]
        );
    }
}
