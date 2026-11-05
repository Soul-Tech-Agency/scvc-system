use super::{NameKind, dictionary, suggest};

fn company(input: &str) -> String {
    suggest(input, NameKind::Company)
}

/// (input, expected). Every ADR 0018 pinned example is in here.
const CASES: &[(&str, &str)] = &[
    // ADR pinned examples
    ("AGROPECUARIA SAO JOAO LTDA", "Agropecuária São João Ltda"),
    (
        "COMERCIO DE PECAS E MAQUINAS AGRICOLAS DO PARANA LTDA - ME",
        "Comércio de Peças e Máquinas Agrícolas do Parana Ltda - ME",
    ),
    ("JOAO DA SILVA", "João da Silva"),
    ("BRF S.A.", "BRF S.A."),
    ("BRF SA", "BRF S.A."),
    (
        "TRANSPORTES IRMAOS XAVIER EIRELI",
        "Transportes Irmãos Xavier Eireli",
    ),
    ("Cerealista Boa Safra Ltda.", "Cerealista Boa Safra Ltda"),
    (
        "COOPERATIVA AGROINDUSTRIAL C.VALE",
        "Cooperativa Agroindustrial C.Vale",
    ),
    ("COMERCIO DE GRAOS E CEREAIS", "Comércio de Grãos e Cereais"),
    // single words and dictionary
    ("AGRO", "Agro"),
    ("COMERCIO DE CEREAIS", "Comércio de Cereais"),
    ("IRMAOS", "Irmãos"),
    ("agro", "Agro"),
    ("INDUSTRIA E COMERCIO", "Indústria e Comércio"),
    ("AGROINDUSTRIA BOA VISTA", "Agroindústria Boa Vista"),
    ("AGROINDUSTRIAL BOA VISTA", "Agroindustrial Boa Vista"),
    ("SERVICOS DE LOGISTICA", "Serviços de Logística"),
    ("DISTRIBUICAO E IMPORTACAO", "Distribuição e Importação"),
    ("EXPORTACAO DE RACOES", "Exportação de Rações"),
    ("MAQUINAS E VEICULOS", "Máquinas e Veículos"),
    (
        "ELETRICA MECANICA TECNICA QUIMICA",
        "Elétrica Mecânica Técnica Química",
    ),
    ("NUTRICAO PRODUCAO", "Nutrição Produção"),
    (
        "REPRESENTACOES ADMINISTRACAO PARTICIPACOES",
        "Representações Administração Participações",
    ),
    (
        "CONSTRUCAO ARMAZEM ARMAZENS ASSOCIACAO",
        "Construção Armazém Armazéns Associação",
    ),
    ("ANTONIO CONCEICAO", "Antônio Conceição"),
    ("SEBASTIAO ESTEVAO", "Sebastião Estêvão"),
    ("SIMOES MAGALHAES GUIMARAES", "Simões Magalhães Guimarães"),
    ("JOSE DA SILVA", "José da Silva"),
    (
        "DISTRIBUIDORA PRODUTOS FERTILIZANTES",
        "Distribuidora Produtos Fertilizantes",
    ),
    ("LUIS CARLOS", "Luis Carlos"),
    ("MARIA DA CONCEIÇÃO", "Maria da Conceição"),
    ("COMÉRCIO DE GRÃOS", "Comércio de Grãos"),
    // connectives
    ("DE OLIVEIRA", "De Oliveira"),
    ("A VOZ DO CAMPO", "A Voz do Campo"),
    (
        "POSTO NA ESTRADA PARA OS AMIGOS",
        "Posto na Estrada para os Amigos",
    ),
    ("FAZENDA SOB O SOL", "Fazenda sob o Sol"),
    ("COM. E IND. SILVA", "Com. e Ind. Silva"),
    // legal forms
    ("FULANO LTDA.", "Fulano Ltda"),
    ("FULANO LIMITADA", "Fulano Ltda"),
    ("fulano ltda", "Fulano Ltda"),
    ("FULANO S/A", "Fulano S.A."),
    ("FULANO S.A", "Fulano S.A."),
    ("FULANO S.A.", "Fulano S.A."),
    ("FULANO SA", "Fulano S.A."),
    ("FULANO ME", "Fulano ME"),
    ("FULANO M.E.", "Fulano ME"),
    ("FULANO - ME", "Fulano - ME"),
    ("FULANO - EPP", "Fulano - EPP"),
    ("FULANO LTDA - EPP", "Fulano Ltda - EPP"),
    ("FULANO E.P.P.", "Fulano EPP"),
    ("FULANO EPP", "Fulano EPP"),
    ("FULANO EIRELI", "Fulano Eireli"),
    ("FULANO EIRELI - ME", "Fulano Eireli - ME"),
    ("FULANO MEI", "Fulano MEI"),
    ("FULANO S/S", "Fulano S/S"),
    ("FULANO SS", "Fulano S/S"),
    ("IRMAOS SILVA & CIA", "Irmãos Silva & Cia."),
    ("IRMAOS SILVA & CIA.", "Irmãos Silva & Cia."),
    ("SILVA E CIA LTDA", "Silva e Cia. Ltda"),
    ("Silva & Cia", "Silva & Cia."),
    ("Comércio Silva LTDA", "Comércio Silva Ltda"),
    ("Comércio Silva Me", "Comércio Silva Me"),
    ("Comércio Silva ME", "Comércio Silva ME"),
    ("Maria Sa", "Maria Sa"),
    // UF codes and no-vowel acronyms
    ("TRANSPORTES MT", "Transportes MT"),
    ("COMERCIO PR", "Comércio PR"),
    ("AGRO (MT)", "Agro (MT)"),
    ("JBS", "JBS"),
    ("BRF", "BRF"),
    ("JBS S.A.", "JBS S.A."),
    ("COOPERATIVA GO PA AM ES", "Cooperativa GO PA AM ES"),
    ("SC TRANSPORTES", "SC Transportes"),
    // roman numerals, digits
    ("FAZENDA SANTA FE II", "Fazenda Santa Fe II"),
    ("USINA SAO JOAO XIII LTDA", "Usina São João XIII Ltda"),
    ("3M DO BRASIL LTDA", "3M do Brasil Ltda"),
    ("POSTO BR163 LTDA", "Posto BR163 Ltda"),
    ("COMERCIO 24 HORAS", "Comércio 24 Horas"),
    ("AGRO 2000 SA", "Agro 2000 S.A."),
    // hyphens, slashes, apostrophes, dots
    ("JOAO-PAULO DA SILVA", "João-Paulo da Silva"),
    ("AUTO-POSTO SAO JOSE", "Auto-Posto São José"),
    ("D'AVILA E FILHOS", "D'Avila e Filhos"),
    ("D'ÁVILA", "D'Ávila"),
    ("O'BRIEN FARM", "O'Brien Farm"),
    ("ROSA'S", "Rosa's"),
    ("L\u{2019}OREAL BRASIL", "L\u{2019}Oreal Brasil"),
    ("ARROZ/FEIJAO", "Arroz/Feijao"),
    (
        "COMERCIO, INDUSTRIA E SERVICOS",
        "Comércio, Indústria e Serviços",
    ),
    // whitespace, control, empty
    ("  AGRO   SANTA   FE  ", "Agro Santa Fe"),
    ("AGRO\tSANTA\nFE", "Agro Santa Fe"),
    ("AGRO\u{00A0}SANTA FE", "Agro Santa Fe"),
    ("AGRO\u{202E}SANTA\u{200B} FE\u{0000}", "Agrosanta Fe"),
    ("", ""),
    ("   ", ""),
    ("\u{200F}\u{0007}", ""),
    ("123", "123"),
    ("---", "---"),
    ("Z", "Z"),
    // mixed case kept as written
    ("Agro Santa Fé Ltda", "Agro Santa Fé Ltda"),
    ("Agro SantaFé", "Agro SantaFé"),
    ("JOÃO da Silva", "JOÃO da Silva"),
    ("McDonald's Brasil", "McDonald's Brasil"),
    // NFC
    ("COMERCIO DE GRA\u{0303}OS", "Comércio de Grãos"),
    ("Cafe\u{0301} Bom", "Café Bom"),
];

#[test]
fn table() {
    let mut failures = Vec::new();
    for (input, expected) in CASES {
        let got = company(input);
        if got != *expected {
            failures.push(format!("{input:?}: expected {expected:?}, got {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn table_has_at_least_sixty_cases() {
    assert!(CASES.len() >= 60, "only {} cases", CASES.len());
}

#[test]
fn is_idempotent_on_every_expected_output() {
    for (input, expected) in CASES {
        if expected.is_empty() {
            continue;
        }
        let again = company(expected);
        assert_eq!(&again, expected, "not stable for input {input:?}");
    }
}

#[test]
fn truncates_at_200_characters_on_a_word_boundary() {
    let input = "ABCDEFGHIJ ".repeat(30);
    let got = company(&input);
    assert!(got.chars().count() <= 200);
    assert!(got.ends_with("Abcdefghij"));
    assert!(!got.ends_with(' '));
}

#[test]
fn truncates_a_single_long_word_hard() {
    let got = company(&"A".repeat(500));
    assert_eq!(got.chars().count(), 200);
}

#[test]
fn exactly_200_characters_is_untouched() {
    let input = "B".repeat(200);
    assert_eq!(company(&input).chars().count(), 200);
}

#[test]
fn dictionary_is_sorted_unique_and_consistent() {
    let entries = dictionary::ENTRIES;
    for pair in entries.windows(2) {
        assert!(
            pair[0].0 < pair[1].0,
            "not sorted: {} / {}",
            pair[0].0,
            pair[1].0
        );
    }
    for (key, value) in entries {
        assert_eq!(*key, strip_accents(value), "key and value disagree: {key}");
        assert_ne!(key, value, "entry without accent: {key}");
        assert!(
            key.chars().all(|c| c.is_ascii_lowercase()),
            "key not plain lower: {key}"
        );
        assert_eq!(dictionary::restore(key), Some(*value));
    }
}

#[test]
fn dictionary_does_not_guess() {
    assert_eq!(dictionary::restore("luis"), None);
    assert_eq!(dictionary::restore("parana"), None);
}

fn strip_accents(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

#[test]
fn person_gets_no_legal_forms() {
    let person = |input: &str| suggest(input, NameKind::Person);
    assert_eq!(person("JOAO DE SA"), "João de Sa");
    assert_eq!(company("JOAO DE SA"), "João de S.A.");
    assert_eq!(person("MARIA ME"), "Maria Me");
    assert_eq!(company("BRF SA"), "BRF S.A.");
    assert_eq!(person("ANA SS"), "Ana SS");
    assert_eq!(person("JOSE MEI"), "José Mei");
    assert_eq!(person("PEDRO LTDA"), "Pedro Ltda");
    assert_eq!(person("CARLOS CIA"), "Carlos Cia");
    // casing, connectives, accents and acronyms still apply
    assert_eq!(person("JOSE DA SILVA MT"), "José da Silva MT");
    assert_eq!(person("Joao Silva"), "Joao Silva");
}

#[test]
fn output_is_nfc_even_when_an_invisible_char_splits_a_combining_mark() {
    use unicode_normalization::is_nfc;
    let got = company("CAFE\u{200B}\u{0301} BOM");
    assert!(is_nfc(&got), "{got:?}");
    assert_eq!(got, "Café Bom");
    let mixed = company("Cafe\u{202E}\u{0301} Bom");
    assert!(is_nfc(&mixed), "{mixed:?}");
    assert_eq!(mixed, "Café Bom");
}
