use super::barcode::{code128c, total_modules};
use super::data::{DanfeData, Item, Party};
use super::font::{advance, fit};

pub const PAGE_WIDTH: f32 = 595.28;
pub const PAGE_HEIGHT: f32 = 841.89;
const LEFT: f32 = 15.0;
const WIDTH: f32 = 565.0;
const LABEL: f32 = 4.6;
const VALUE: f32 = 6.6;
const ROW: f32 = 20.0;
const ITEM_ROW: f32 = 11.0;
const FIRST_TABLE: (f32, f32) = (414.0, 700.0);
const NEXT_TABLE: (f32, f32) = (175.0, 815.0);

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Bar {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    Text {
        x: f32,
        y: f32,
        size: f32,
        text: String,
        shade: u8,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    pub ops: Vec<Op>,
}

impl Page {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.ops.push(Op::Rect { x, y, w, h });
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.ops.push(Op::Line { x1, y1, x2, y2 });
    }

    fn text(&mut self, x: f32, y: f32, size: f32, text: &str) {
        self.shaded(x, y, size, text, 0);
    }

    fn shaded(&mut self, x: f32, y: f32, size: f32, text: &str, shade: u8) {
        if !text.is_empty() {
            self.ops.push(Op::Text {
                x,
                y,
                size,
                text: text.to_string(),
                shade,
            });
        }
    }

    fn centered(&mut self, x: f32, y: f32, w: f32, size: f32, text: &str) {
        let text = fit(text, w, size);
        let used = text.chars().count() as f32 * advance(size);
        self.text(x + (w - used) / 2.0, y, size, &text);
    }

    fn field(&mut self, x: f32, y: f32, w: f32, label: &str, value: &str) {
        self.rect(x, y, w, ROW);
        self.text(x + 2.0, y + 6.0, LABEL, &fit(label, w - 4.0, LABEL));
        self.text(x + 2.0, y + 16.0, VALUE, &fit(value, w - 4.0, VALUE));
    }

    fn fields(&mut self, y: f32, columns: &[(f32, &str, &str)]) {
        let mut x = LEFT;
        for (w, label, value) in columns {
            self.field(x, y, *w, label, value);
            x += w;
        }
    }

    fn title(&mut self, y: f32, text: &str) {
        self.text(LEFT, y - 1.0, 5.6, text);
    }
}

pub fn wrap(text: &str, width: f32, size: f32) -> Vec<String> {
    let fits = (width / advance(size) + 1e-3).floor().max(1.0) as usize;
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let word: String = word.chars().take(fits).collect();
        let extra = usize::from(!line.is_empty());
        if line.chars().count() + extra + word.chars().count() > fits {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn grouped_key(key: &str) -> String {
    key.as_bytes()
        .chunks(4)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

fn address(party: &Party) -> String {
    [party.street.as_str(), party.district.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" - ")
}

fn header(page: &mut Page, data: &DanfeData, y: f32, sheet: usize, sheets: usize) {
    let height = 110.0;
    page.rect(LEFT, y, 230.0, height);
    let mut line_y = y + 14.0;
    for line in wrap(&data.emitter.name, 222.0, 8.0).into_iter().take(2) {
        page.text(LEFT + 4.0, line_y, 8.0, &line);
        line_y += 11.0;
    }
    for line in [
        address(&data.emitter),
        format!("{} - {}", data.emitter.city, data.emitter.state),
        format!("CEP: {}", data.emitter.zip),
    ] {
        line_y += 3.0;
        page.text(LEFT + 4.0, line_y, 6.0, &fit(&line, 222.0, 6.0));
        line_y += 7.0;
    }

    let danfe_x = LEFT + 230.0;
    page.rect(danfe_x, y, 95.0, height);
    page.centered(danfe_x, y + 16.0, 95.0, 12.0, "DANFE");
    page.centered(danfe_x, y + 27.0, 95.0, 5.0, "DOCUMENTO AUXILIAR DA");
    page.centered(danfe_x, y + 34.0, 95.0, 5.0, "NOTA FISCAL ELETRÔNICA");
    page.text(danfe_x + 6.0, y + 48.0, 5.5, "0 - ENTRADA");
    page.text(danfe_x + 6.0, y + 56.0, 5.5, "1 - SAÍDA");
    page.rect(danfe_x + 70.0, y + 44.0, 14.0, 14.0);
    page.text(danfe_x + 74.0, y + 54.0, 8.0, &data.operation_type);
    page.centered(danfe_x, y + 74.0, 95.0, 7.0, &format!("Nº {}", data.number));
    page.centered(
        danfe_x,
        y + 85.0,
        95.0,
        7.0,
        &format!("SÉRIE {}", data.series),
    );
    page.centered(
        danfe_x,
        y + 96.0,
        95.0,
        6.0,
        &format!("FOLHA {sheet}/{sheets}"),
    );

    let key_x = LEFT + 325.0;
    page.rect(key_x, y, 240.0, height);
    if let Some(bars) = code128c(&data.access_key) {
        let module = 228.0 / total_modules(&bars) as f32;
        for bar in bars {
            page.ops.push(Op::Bar {
                x: key_x + 6.0 + bar.module as f32 * module,
                y: y + 5.0,
                w: bar.width as f32 * module,
                h: 36.0,
            });
        }
    }
    page.field(
        key_x,
        y + 46.0,
        240.0,
        "CHAVE DE ACESSO",
        &grouped_key(&data.access_key),
    );
    page.centered(
        key_x,
        y + 80.0,
        240.0,
        5.4,
        "Consulta de autenticidade no portal nacional da NF-e",
    );
    page.centered(
        key_x,
        y + 88.0,
        240.0,
        5.4,
        "www.nfe.fazenda.gov.br/portal ou no site da Sefaz Autorizadora",
    );
}

fn item_columns() -> [(f32, &'static str); 12] {
    [
        (50.0, "CÓDIGO"),
        (143.0, "DESCRIÇÃO DO PRODUTO / SERVIÇO"),
        (40.0, "NCM/SH"),
        (25.0, "O/CST"),
        (25.0, "CFOP"),
        (22.0, "UN"),
        (50.0, "QUANT"),
        (52.0, "VALOR UNIT"),
        (50.0, "VALOR TOTAL"),
        (45.0, "BC ICMS"),
        (35.0, "VALOR ICMS"),
        (28.0, "ALÍQ. ICMS"),
    ]
}

fn item_values(item: &Item) -> [&str; 12] {
    [
        &item.code,
        &item.description,
        &item.ncm,
        &item.cst,
        &item.cfop,
        &item.unit,
        &item.quantity,
        &item.unit_price,
        &item.total,
        &item.icms_base,
        &item.icms_value,
        &item.icms_rate,
    ]
}

fn rows_between((top, bottom): (f32, f32)) -> usize {
    ((bottom - top - 14.0) / ITEM_ROW).floor() as usize
}

fn items_table(page: &mut Page, (top, bottom): (f32, f32), items: &[Item]) {
    page.title(top - 3.0, "DADOS DOS PRODUTOS / SERVIÇOS");
    page.rect(LEFT, top, WIDTH, bottom - top);
    page.line(LEFT, top + 14.0, LEFT + WIDTH, top + 14.0);
    let mut x = LEFT;
    for (index, (width, label)) in item_columns().iter().enumerate() {
        if index > 0 {
            page.line(x, top, x, bottom);
        }
        page.text(x + 1.5, top + 9.0, LABEL, &fit(label, width - 3.0, LABEL));
        x += width;
    }
    let mut y = top + 14.0 + ITEM_ROW - 3.0;
    for item in items {
        let mut x = LEFT;
        for ((width, _), value) in item_columns().iter().zip(item_values(item)) {
            page.text(x + 1.5, y, 6.0, &fit(value, width - 3.0, 6.0));
            x += width;
        }
        y += ITEM_ROW;
    }
}

fn watermark(page: &mut Page, data: &DanfeData) {
    if data.homologation {
        page.shaded(LEFT + 120.0, 560.0, 26.0, "SEM VALOR FISCAL", 170);
        page.shaded(
            LEFT + 70.0,
            585.0,
            11.0,
            "NF-E EMITIDA EM AMBIENTE DE HOMOLOGAÇÃO",
            170,
        );
    }
}

pub fn layout(data: &DanfeData) -> Vec<Page> {
    let first_rows = rows_between(FIRST_TABLE);
    let next_rows = rows_between(NEXT_TABLE);
    let rest = data.items.len().saturating_sub(first_rows);
    let sheets = 1 + rest.div_ceil(next_rows.max(1));
    let mut pages = Vec::with_capacity(sheets);

    let mut page = Page::default();
    page.rect(LEFT, 15.0, 465.0, 36.0);
    page.text(
        LEFT + 3.0,
        24.0,
        5.0,
        &fit(
            &format!(
                "RECEBEMOS DE {} OS PRODUTOS E/OU SERVIÇOS CONSTANTES DA NOTA FISCAL ELETRÔNICA INDICADA AO LADO",
                data.emitter.name
            ),
            459.0,
            5.0,
        ),
    );
    page.field(LEFT, 31.0, 100.0, "DATA DE RECEBIMENTO", "");
    page.field(
        LEFT + 100.0,
        31.0,
        365.0,
        "IDENTIFICAÇÃO E ASSINATURA DO RECEBEDOR",
        "",
    );
    page.rect(LEFT + 465.0, 15.0, 100.0, 36.0);
    page.centered(LEFT + 465.0, 25.0, 100.0, 8.0, "NF-e");
    page.centered(
        LEFT + 465.0,
        36.0,
        100.0,
        6.5,
        &format!("Nº {}", data.number),
    );
    page.centered(
        LEFT + 465.0,
        46.0,
        100.0,
        6.5,
        &format!("SÉRIE {}", data.series),
    );
    page.line(LEFT, 56.0, LEFT + WIDTH, 56.0);

    header(&mut page, data, 60.0, 1, sheets);
    page.fields(
        170.0,
        &[
            (325.0, "NATUREZA DA OPERAÇÃO", &data.nature),
            (240.0, "PROTOCOLO DE AUTORIZAÇÃO DE USO", &data.protocol),
        ],
    );
    page.fields(
        190.0,
        &[
            (
                188.0,
                "INSCRIÇÃO ESTADUAL",
                &data.emitter.state_registration,
            ),
            (188.0, "INSC. ESTADUAL DO SUBST. TRIBUT.", ""),
            (189.0, "CNPJ / CPF", &data.emitter.document),
        ],
    );

    let recipient = &data.recipient;
    page.title(214.0, "DESTINATÁRIO / REMETENTE");
    page.fields(
        216.0,
        &[
            (340.0, "NOME / RAZÃO SOCIAL", &recipient.name),
            (125.0, "CNPJ / CPF", &recipient.document),
            (100.0, "DATA DA EMISSÃO", &data.issued_on),
        ],
    );
    page.fields(
        236.0,
        &[
            (270.0, "ENDEREÇO", &recipient.street),
            (120.0, "BAIRRO / DISTRITO", &recipient.district),
            (75.0, "CEP", &recipient.zip),
            (100.0, "DATA DA SAÍDA / ENTRADA", ""),
        ],
    );
    page.fields(
        256.0,
        &[
            (220.0, "MUNICÍPIO", &recipient.city),
            (30.0, "UF", &recipient.state),
            (95.0, "FONE / FAX", &recipient.phone),
            (120.0, "INSCRIÇÃO ESTADUAL", &recipient.state_registration),
            (100.0, "HORA DA SAÍDA / ENTRADA", ""),
        ],
    );

    page.title(282.0, "FATURA / DUPLICATAS");
    page.rect(LEFT, 284.0, WIDTH, 22.0);
    for (index, duplicate) in data.duplicates.iter().take(6).enumerate() {
        let x = LEFT + 3.0 + index as f32 * 94.0;
        page.text(
            x,
            292.0,
            5.6,
            &format!("{}  {}", duplicate.number, duplicate.due),
        );
        page.text(x, 301.0, 5.6, &format!("R$ {}", duplicate.amount));
    }

    let totals = &data.totals;
    page.title(312.0, "CÁLCULO DO IMPOSTO");
    page.fields(
        314.0,
        &[
            (113.0, "BASE DE CÁLCULO DO ICMS", &totals.icms_base),
            (113.0, "VALOR DO ICMS", &totals.icms),
            (113.0, "BASE DE CÁLC. ICMS S.T.", &totals.icms_st_base),
            (113.0, "VALOR DO ICMS SUBST.", &totals.icms_st),
            (113.0, "VALOR TOTAL DOS PRODUTOS", &totals.products),
        ],
    );
    page.fields(
        334.0,
        &[
            (94.0, "VALOR DO FRETE", &totals.freight),
            (94.0, "VALOR DO SEGURO", &totals.insurance),
            (94.0, "DESCONTO", &totals.discount),
            (94.0, "OUTRAS DESPESAS", &totals.other),
            (94.0, "VALOR DO IPI", &totals.ipi),
            (95.0, "VALOR TOTAL DA NOTA", &totals.total),
        ],
    );

    let carrier = &data.carrier;
    page.title(362.0, "TRANSPORTADOR / VOLUMES TRANSPORTADOS");
    page.fields(
        364.0,
        &[
            (200.0, "NOME / RAZÃO SOCIAL", &carrier.name),
            (110.0, "FRETE POR CONTA", &data.freight_mode),
            (70.0, "CÓDIGO ANTT", ""),
            (75.0, "PLACA DO VEÍCULO", ""),
            (25.0, "UF", ""),
            (85.0, "CNPJ / CPF", &carrier.document),
        ],
    );
    page.fields(
        384.0,
        &[
            (270.0, "ENDEREÇO", &carrier.street),
            (160.0, "MUNICÍPIO", &carrier.city),
            (25.0, "UF", &carrier.state),
            (110.0, "INSCRIÇÃO ESTADUAL", &carrier.state_registration),
        ],
    );

    let first = data.items.len().min(first_rows);
    items_table(&mut page, FIRST_TABLE, &data.items[..first]);

    page.title(708.0, "DADOS ADICIONAIS");
    page.rect(LEFT, 710.0, 380.0, 110.0);
    page.text(LEFT + 2.0, 716.0, LABEL, "INFORMAÇÕES COMPLEMENTARES");
    let mut y = 726.0;
    for line in wrap(&data.additional_info, 374.0, 6.0).into_iter().take(13) {
        page.text(LEFT + 3.0, y, 6.0, &line);
        y += 7.4;
    }
    page.rect(LEFT + 380.0, 710.0, 185.0, 110.0);
    page.text(LEFT + 382.0, 716.0, LABEL, "RESERVADO AO FISCO");
    watermark(&mut page, data);
    pages.push(page);

    for (index, chunk) in data.items[first..].chunks(next_rows.max(1)).enumerate() {
        let mut page = Page::default();
        header(&mut page, data, 15.0, index + 2, sheets);
        page.fields(
            125.0,
            &[
                (325.0, "NATUREZA DA OPERAÇÃO", &data.nature),
                (240.0, "PROTOCOLO DE AUTORIZAÇÃO DE USO", &data.protocol),
            ],
        );
        items_table(&mut page, NEXT_TABLE, chunk);
        watermark(&mut page, data);
        pages.push(page);
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::super::data::read;
    use super::super::data::tests::authorized_xml;
    use super::*;

    fn texts(page: &Page) -> Vec<String> {
        page.ops
            .iter()
            .filter_map(|op| match op {
                Op::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_first_sheet_shows_the_key_the_parties_the_items_and_the_watermark() {
        let pages = layout(&read(&authorized_xml()).unwrap());
        let texts = texts(&pages[0]);

        assert_eq!(pages.len(), 1);
        for expected in [
            "DANFE",
            "4126 1011 2223 3300 0181 5500 1000 0000 4211 2345 6784",
            "Nº 000.000.042",
            "FOLHA 1/1",
            "529.982.247-25",
            "Milho em grão",
            "60.000,00",
            "SEM VALOR FISCAL",
            "Texto legal Pedido 123",
        ] {
            assert!(texts.iter().any(|text| text == expected), "{expected}");
        }
        assert!(pages[0].ops.iter().any(|op| matches!(op, Op::Bar { .. })));
    }

    #[test]
    fn a_unit_price_with_ten_decimals_is_printed_whole() {
        let xml = authorized_xml().replace("2.0000000000", "12.1666666667");

        let pages = layout(&read(&xml).unwrap());

        assert!(texts(&pages[0]).iter().any(|text| text == "12,1666666667"));
        let width: f32 = item_columns().iter().map(|(width, _)| width).sum();
        assert_eq!(width, WIDTH);
    }

    #[test]
    fn many_items_continue_on_more_sheets() {
        let mut data = read(&authorized_xml()).unwrap();
        let item = data.items[0].clone();
        data.items = vec![item; 120];
        data.homologation = false;

        let pages = layout(&data);

        assert_eq!(
            pages.len(),
            1 + (120 - rows_between(FIRST_TABLE)).div_ceil(rows_between(NEXT_TABLE))
        );
        assert!(
            texts(&pages[1])
                .iter()
                .any(|text| text == &format!("FOLHA 2/{}", pages.len()))
        );
        assert!(
            !texts(&pages[0])
                .iter()
                .any(|text| text == "SEM VALOR FISCAL")
        );
    }

    #[test]
    fn wraps_long_text_by_words_within_the_width() {
        let lines = wrap(
            "um texto legal bem comprido para a nota",
            advance(6.0) * 12.0,
            6.0,
        );

        assert_eq!(lines, ["um texto", "legal bem", "comprido", "para a nota"]);
        assert!(lines.iter().all(|line| line.chars().count() <= 12));
    }
}
