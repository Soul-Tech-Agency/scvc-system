"""Converts the tabs of the grain control spreadsheet (.xlsx) into CSV files for the reconciliation dry run.

Standard library only. Reads the cached cell values; never evaluates formulas, never runs macros.
The input is untrusted: sizes are capped, XML is parsed by expat without external entities.

Usage (run with `python3 -I`, from any directory except the inbox):

    python3 -I docs/ops/checks/tools/xlsx_to_csv.py --raw  <file.xlsx> <output-dir>
    python3 -I docs/ops/checks/tools/xlsx_to_csv.py        <file.xlsx> <output-dir>

`--raw` writes one CSV per tab with every column (for inspection). The default writes the
normalized CSVs the dry run loads with \\copy (see docs/ops/checks/README.md, "Mapeamento").
The output directory must be outside every git worktree (the CSVs hold personal data).
"""

import csv
import datetime
import os
import re
import sys
import unicodedata
import zipfile
import xml.etree.ElementTree as ET
from decimal import Decimal, InvalidOperation

NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
REL_NS = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id"
MAX_MEMBER_BYTES = 64 * 1024 * 1024
MAX_TOTAL_BYTES = 256 * 1024 * 1024
MAX_ROWS = 100_000
MAX_COLS = 200
BUILTIN_DATE_FORMATS = set(range(14, 23)) | {45, 46, 47}
EXCEL_EPOCH = datetime.date(1899, 12, 30)


def fail(message):
    print(f"erro: {message}", file=sys.stderr)
    sys.exit(2)


def read_member(archive, name):
    try:
        info = archive.getinfo(name)
    except KeyError:
        return None
    if info.file_size > MAX_MEMBER_BYTES:
        fail(f"parte {name} grande demais ({info.file_size} bytes)")
    return archive.read(name)


def parse_xml(data):
    if b"<!DOCTYPE" in data[:4096] or b"<!ENTITY" in data:
        fail("XML com DOCTYPE/ENTITY recusado")
    return ET.fromstring(data)


def shared_strings(archive):
    data = read_member(archive, "xl/sharedStrings.xml")
    if data is None:
        return []
    root = parse_xml(data)
    strings = []
    for si in root.findall("m:si", NS):
        strings.append("".join(t.text or "" for t in si.iter(f"{{{NS['m']}}}t")))
    return strings


def date_styles(archive):
    data = read_member(archive, "xl/styles.xml")
    if data is None:
        return set()
    root = parse_xml(data)
    custom = {}
    numfmts = root.find("m:numFmts", NS)
    if numfmts is not None:
        for fmt in numfmts.findall("m:numFmt", NS):
            code = re.sub(r'"[^"]*"|\[[^\]]*\]', "", fmt.get("formatCode", ""))
            custom[int(fmt.get("numFmtId"))] = bool(re.search(r"[dmy]", code, re.I)) and "#" not in code
    result = set()
    xfs = root.find("m:cellXfs", NS)
    if xfs is not None:
        for index, xf in enumerate(xfs.findall("m:xf", NS)):
            fmt_id = int(xf.get("numFmtId", "0"))
            if fmt_id in BUILTIN_DATE_FORMATS or custom.get(fmt_id, False):
                result.add(index)
    return result


def sheet_paths(archive):
    workbook = parse_xml(read_member(archive, "xl/workbook.xml"))
    rels = parse_xml(read_member(archive, "xl/_rels/workbook.xml.rels"))
    targets = {rel.get("Id"): rel.get("Target") for rel in rels}
    sheets = []
    for sheet in workbook.find("m:sheets", NS):
        target = targets[sheet.get(REL_NS)].lstrip("/")
        path = target if target.startswith("xl/") else f"xl/{target}"
        if ".." in path:
            fail("caminho de aba inválido")
        sheets.append((sheet.get("name"), path))
    return sheets


def column_index(ref):
    letters = re.match(r"[A-Z]+", ref).group(0)
    index = 0
    for letter in letters:
        index = index * 26 + (ord(letter) - 64)
    return index - 1


def column_letter(index):
    letters = ""
    index += 1
    while index:
        index, rest = divmod(index - 1, 26)
        letters = chr(65 + rest) + letters
    return letters


def cell_value(cell, strings, dates):
    kind = cell.get("t")
    value = cell.find("m:v", NS)
    if kind == "inlineStr":
        node = cell.find("m:is", NS)
        return "".join(t.text or "" for t in node.iter(f"{{{NS['m']}}}t")) if node is not None else ""
    if value is None or value.text is None:
        return ""
    text = value.text
    if kind == "s":
        return strings[int(text)]
    if kind in ("str", "e", "b"):
        return text
    if int(cell.get("s", "0")) in dates:
        try:
            serial = float(text)
        except ValueError:
            return text
        if 1 <= serial < 2958466:
            return (EXCEL_EPOCH + datetime.timedelta(days=int(serial))).isoformat()
    try:
        number = Decimal(text)
    except InvalidOperation:
        return text
    rounded = number.quantize(Decimal("0.0000001")).normalize()
    return format(rounded, "f")


def read_sheet(archive, path, strings, dates):
    root = parse_xml(read_member(archive, path))
    rows = {}
    data = root.find("m:sheetData", NS)
    for row in data.findall("m:row", NS):
        number = int(row.get("r"))
        if number > MAX_ROWS:
            fail("aba com linhas demais")
        cells = {}
        for cell in row.findall("m:c", NS):
            col = column_index(cell.get("r"))
            if col >= MAX_COLS:
                continue
            value = cell_value(cell, strings, dates)
            if value != "":
                cells[col] = value
        if cells:
            rows[number] = cells
    return rows


def open_workbook(path):
    archive = zipfile.ZipFile(path)
    total = sum(info.file_size for info in archive.infolist())
    if total > MAX_TOTAL_BYTES:
        fail("arquivo descompactado grande demais")
    if any(name.endswith("vbaProject.bin") for name in archive.namelist()):
        print("aviso: o arquivo tem macros; elas são ignoradas", file=sys.stderr)
    return archive


def slug(name):
    plain = unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode().lower()
    return re.sub(r"[^a-z0-9]+", "_", plain).strip("_")


def norm_header(text):
    plain = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode().upper()
    return re.sub(r"\s+", " ", plain).strip()


def write_raw(sheets, out_dir):
    for name, rows in sheets.items():
        width = max((max(cells) + 1 for cells in rows.values()), default=0)
        target = os.path.join(out_dir, f"raw_{slug(name)}.csv")
        with open(target, "w", newline="", encoding="utf-8") as handle:
            writer = csv.writer(handle)
            writer.writerow(["row"] + [column_letter(i) for i in range(width)])
            for number in sorted(rows):
                writer.writerow([number] + [rows[number].get(i, "") for i in range(width)])
        os.chmod(target, 0o600)
        print(f"{target}: {len(rows)} linhas")


TABS = {
    "CONTRATOS VENDA": (
        "contratos_venda.csv",
        [
            ("codigo", "CONTRATO", "text"),
            ("comprador", "COMPRADOR", "text"),
            ("produto", "PRODUTO", "text"),
            ("safra", "SAFRA", "text"),
            ("sacas", "SC CONTRATADAS", "number"),
            ("preco_saca", "PRECO FIXO R$/SC", "number"),
            ("tipo_preco", "TIPO PRECO", "text"),
            ("entrega_inicio", "ENTREGA INICIO", "date"),
            ("entrega_fim", "ENTREGA FIM", "date"),
            ("recebimento_previsto", "RECEBIMENTO PREVISTO", "date"),
            ("valor_recebido", "VALOR RECEBIDO", "number"),
            ("status", "STATUS", "text"),
        ],
        lambda row: row["codigo"] and row["sacas"],
    ),
    "SAIDA": (
        "saida.csv",
        [
            ("data", "DATA", "date"),
            ("comprador", "COMPRADOR", "text"),
            ("kg", "KG", "number"),
            ("sacas", "SACAS", "number"),
            ("ticket", "TICKET", "ticket"),
            ("contrato", "CONTRATO VENDA", "text"),
            ("preco_saca", "R$/SC", "number"),
            ("valor", "VALOR", "number"),
            ("forma_pagto", "FORMA PAGTO", "text"),
            ("vencimento", "VENCIMENTO", "date"),
            ("pago_em", "PAGO EM", "text"),
            ("status", "STATUS", "text"),
        ],
        lambda row: row["data"] and row["ticket"],
    ),
    "FIXACOES": (
        "fixacoes.csv",
        [
            ("data", "DATA", "date"),
            ("tipo", "TIPO", "text"),
            ("contrato", "CONTRATO", "text"),
            ("sacas", "SACAS FIXADAS", "number"),
            ("preco_saca", "R$/SC", "number"),
            ("valor", "VALOR", "number"),
            ("pago_em", "PAGO EM", "text"),
        ],
        lambda row: row["data"] and row["contrato"],
    ),
}
AGGREGATED_HEADER = ["grupo", "ticket", "valor_pago", "data_pago"]
MAP_HEADER = ["codigo_planilha", "numero_sistema"]


def typed(value, kind, where):
    value = value.strip()
    if value == "":
        return ""
    if kind == "date":
        if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", value):
            fail(f"{where}: data inválida")
        return value
    if kind == "number":
        try:
            return format(Decimal(value), "f")
        except InvalidOperation:
            fail(f"{where}: número inválido")
    if kind == "ticket":
        if not re.fullmatch(r"\d{1,9}", value):
            fail(f"{where}: ticket deve ter só dígitos")
        return value
    return value[:200]


def write_normalized(sheets, out_dir):
    by_key = {norm_header(name): rows for name, rows in sheets.items()}
    for tab, (file_name, columns, keep) in TABS.items():
        rows = by_key.get(tab)
        if rows is None:
            fail(f"aba {tab} não encontrada")
        headers = {norm_header(text): col for col, text in rows.get(1, {}).items()}
        positions = []
        for field, header, kind in columns:
            if header not in headers:
                fail(f"aba {tab}: coluna {header} não encontrada")
            positions.append((field, headers[header], kind))
        target = os.path.join(out_dir, file_name)
        written = skipped = 0
        with open(target, "w", newline="", encoding="utf-8") as handle:
            writer = csv.writer(handle)
            writer.writerow(["linha"] + [field for field, _, _ in positions])
            for number in sorted(rows):
                if number == 1:
                    continue
                cells = rows[number]
                raw = {field: cells.get(col, "").strip() for field, col, _ in positions}
                if not keep(raw):
                    skipped += 1
                    continue
                record = [typed(raw[field], kind, f"{tab} linha {number}, {field}") for field, _, kind in positions]
                writer.writerow([number] + record)
                written += 1
        os.chmod(target, 0o600)
        print(f"{target}: {written} linhas ({skipped} linhas de texto ou vazias ignoradas)")
    for file_name, header, hint in (
        ("pagamentos_agregados.csv", AGGREGATED_HEADER, "preencha quando chegar a lista de cargas"),
        ("mapa_contratos.csv", MAP_HEADER, "preencha só se o RC-1 disser que um contrato não foi achado"),
    ):
        target = os.path.join(out_dir, file_name)
        if not os.path.exists(target):
            with open(target, "w", newline="", encoding="utf-8") as handle:
                csv.writer(handle).writerow(header)
            os.chmod(target, 0o600)
            print(f"{target}: criado vazio (só o cabeçalho); {hint}")


def main(argv):
    raw = "--raw" in argv
    args = [a for a in argv if a != "--raw"]
    if len(args) != 2:
        fail(__doc__)
    source, out_dir = args
    os.makedirs(out_dir, mode=0o700, exist_ok=True)
    archive = open_workbook(source)
    strings = shared_strings(archive)
    dates = date_styles(archive)
    sheets = {name: read_sheet(archive, path, strings, dates) for name, path in sheet_paths(archive)}
    if raw:
        write_raw(sheets, out_dir)
    else:
        write_normalized(sheets, out_dir)


if __name__ == "__main__":
    main(sys.argv[1:])
