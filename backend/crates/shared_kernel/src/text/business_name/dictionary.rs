//! The fixed accent dictionary of the partner naming rule (ADR 0018, rule step 7).
//!
//! Keys are the lower-case, unaccented spelling; values are the lower-case accented
//! spelling. Only unambiguous words are listed. The list is extended by pull request
//! with a test, and is never learned from data. Words that need no accent
//! (Distribuidora, Produtos, Fertilizantes, Cerealista, Transportes) are not listed.
//!
//! The table MUST stay sorted by key (checked by a test) so lookups can bisect.

pub(super) const ENTRIES: &[(&str, &str)] = &[
    ("administracao", "administração"),
    ("administracoes", "administrações"),
    ("agricola", "agrícola"),
    ("agricolas", "agrícolas"),
    ("agroindustria", "agroindústria"),
    ("agroindustrias", "agroindústrias"),
    ("agropecuaria", "agropecuária"),
    ("agropecuarias", "agropecuárias"),
    ("antonio", "antônio"),
    ("armazem", "armazém"),
    ("armazens", "armazéns"),
    ("associacao", "associação"),
    ("associacoes", "associações"),
    ("comercio", "comércio"),
    ("conceicao", "conceição"),
    ("construcao", "construção"),
    ("construcoes", "construções"),
    ("distribuicao", "distribuição"),
    ("distribuicoes", "distribuições"),
    ("eletrica", "elétrica"),
    ("eletricas", "elétricas"),
    ("estevao", "estêvão"),
    ("exportacao", "exportação"),
    ("exportacoes", "exportações"),
    ("graos", "grãos"),
    ("guimaraes", "guimarães"),
    ("importacao", "importação"),
    ("importacoes", "importações"),
    ("industria", "indústria"),
    ("industrias", "indústrias"),
    ("irmaos", "irmãos"),
    ("joao", "joão"),
    ("jose", "josé"),
    ("logistica", "logística"),
    ("magalhaes", "magalhães"),
    ("maquina", "máquina"),
    ("maquinas", "máquinas"),
    ("mecanica", "mecânica"),
    ("mecanicas", "mecânicas"),
    ("nutricao", "nutrição"),
    ("participacao", "participação"),
    ("participacoes", "participações"),
    ("peca", "peça"),
    ("pecas", "peças"),
    ("producao", "produção"),
    ("quimica", "química"),
    ("quimicas", "químicas"),
    ("racao", "ração"),
    ("racoes", "rações"),
    ("representacao", "representação"),
    ("representacoes", "representações"),
    ("sao", "são"),
    ("sebastiao", "sebastião"),
    ("servico", "serviço"),
    ("servicos", "serviços"),
    ("simoes", "simões"),
    ("tecnica", "técnica"),
    ("tecnicas", "técnicas"),
    ("veiculo", "veículo"),
    ("veiculos", "veículos"),
];

/// Accented lower-case spelling of an unaccented lower-case word, if listed.
pub(super) fn restore(unaccented_lower: &str) -> Option<&'static str> {
    ENTRIES
        .binary_search_by(|(key, _)| (*key).cmp(unaccented_lower))
        .ok()
        .map(|index| ENTRIES[index].1)
}
