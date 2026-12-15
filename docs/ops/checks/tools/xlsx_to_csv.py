"""Converts the tabs of the grain control spreadsheet (.xlsx) into CSV files for the reconciliation dry run.

Standard library only. Reads the cached cell values; never evaluates formulas, never runs macros.
The input is untrusted: sizes and counts are capped, every XML part must be UTF-8 and is refused
when it declares a DOCTYPE or an ENTITY, and expat never resolves external entities.

Usage (run with `python3 -I`, from any directory outside the data folder):

    python3 -I docs/ops/checks/tools/xlsx_to_csv.py --raw  <file.xlsx> <output-dir>
    python3 -I docs/ops/checks/tools/xlsx_to_csv.py        <file.xlsx> <output-dir>

The default parses only the three mapped tabs and writes the normalized CSVs the dry run loads
with \\copy (docs/ops/checks/README.md, "Mapeamento da planilha"). `--raw` writes every tab with
every column, for inspection; text cells that a spreadsheet would read as a formula get a leading '.
The output directory must be outside every git work tree, owned by the current user, and is kept
at mode 0700; every file is written with mode 0600 and never through a symbolic link.
"""

import csv
import datetime
import io
import os
import re
import stat
import sys
import unicodedata
import zipfile
import xml.etree.ElementTree as ET
from decimal import ROUND_HALF_EVEN, Decimal, InvalidOperation

NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
REL_NS = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id"
MAX_MEMBER_BYTES = 64 * 1024 * 1024
MAX_TOTAL_BYTES = 256 * 1024 * 1024
MAX_SHEETS = 50
MAX_ROWS = 100_000
MAX_COLS = 200
MAX_NUMBER_DIGITS = 15
NUMBER_SCALE = Decimal("0.0000001")
BUILTIN_DATE_FORMATS = set(range(14, 23)) | {45, 46, 47}
EXCEL_EPOCH = datetime.date(1899, 12, 30)
XML_DECLARATION = re.compile(rb"^\s*<\?xml[^>]*?encoding\s*=\s*[\"']([A-Za-z0-9._-]+)[\"']")
FORMULA_START = ("=", "+", "-", "@", "\t", "\r")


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
    if data.startswith((b"\xff\xfe", b"\xfe\xff")) or b"\x00" in data[:4]:
        fail("XML em UTF-16 recusado")
    if data.startswith(b"\xef\xbb\xbf"):
        data = data[3:]
    declared = XML_DECLARATION.match(data)
    if declared and declared.group(1).lower() not in (b"utf-8", b"utf8"):
        fail("XML com codificação diferente de UTF-8 recusado")
    if b"<!DOCTYPE" in data or b"<!ENTITY" in data:
        fail("XML com DOCTYPE/ENTITY recusado")
    return ET.fromstring(data)


def shared_strings(archive):
    data = read_member(archive, "xl/sharedStrings.xml")
    if data is None:
        return []
    root = parse_xml(data)
    return ["".join(t.text or "" for t in si.iter(f"{{{NS['m']}}}t")) for si in root.findall("m:si", NS)]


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
    workbook_data = read_member(archive, "xl/workbook.xml")
    rels_data = read_member(archive, "xl/_rels/workbook.xml.rels")
    if workbook_data is None or rels_data is None:
        fail("arquivo .xlsx incompleto: faltam xl/workbook.xml ou xl/_rels/workbook.xml.rels")
    workbook = parse_xml(workbook_data)
    rels = parse_xml(rels_data)
    targets = {rel.get("Id"): rel.get("Target") for rel in rels}
    sheets = []
    seen = set()
    for sheet in workbook.find("m:sheets", NS):
        target = (targets.get(sheet.get(REL_NS)) or "").lstrip("/")
        path = target if target.startswith("xl/") else f"xl/{target}"
        if ".." in path or not re.fullmatch(r"xl/worksheets/[A-Za-z0-9_]+\.xml", path):
            fail("caminho de aba inválido")
        if path in seen:
            fail("duas abas apontam para a mesma parte do arquivo")
        seen.add(path)
        sheets.append((sheet.get("name"), path))
        if len(sheets) > MAX_SHEETS:
            fail("abas demais")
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


def bounded_number(text):
    try:
        number = Decimal(text)
    except InvalidOperation:
        return None
    if not number.is_finite() or number.adjusted() > MAX_NUMBER_DIGITS:
        return None
    return number


def plain_number(number):
    rounded = number.quantize(NUMBER_SCALE, rounding=ROUND_HALF_EVEN)
    if rounded.is_zero():
        return "0"
    return format(rounded.normalize(), "f")


def cell_value(cell, strings, dates, where):
    kind = cell.get("t")
    value = cell.find("m:v", NS)
    if kind == "inlineStr":
        node = cell.find("m:is", NS)
        return "".join(t.text or "" for t in node.iter(f"{{{NS['m']}}}t")) if node is not None else ""
    if value is None or value.text is None:
        return ""
    text = value.text
    if kind == "s":
        index = int(text)
        if not 0 <= index < len(strings):
            fail("referência de texto inválida")
        return strings[index]
    if kind in ("str", "e", "b", "d"):
        return text
    if int(cell.get("s", "0")) in dates:
        try:
            serial = float(text)
        except ValueError:
            return text
        if 1 <= serial < 2958466:
            return (EXCEL_EPOCH + datetime.timedelta(days=int(serial))).isoformat()
    number = bounded_number(text)
    if number is None:
        fail(f"{where}: número inválido ou grande demais")
    return plain_number(number)


def read_sheet(archive, path, strings, dates):
    root = parse_xml(read_member(archive, path))
    rows = {}
    data = root.find("m:sheetData", NS)
    for row in data.findall("m:row", NS):
        ref = row.get("r")
        if ref is None or not re.fullmatch(r"[0-9]{1,7}", ref):
            fail("linha sem número (atributo r) na aba")
        number = int(ref)
        if number > MAX_ROWS:
            fail("aba com linhas demais")
        cells = {}
        for cell in row.findall("m:c", NS):
            cell_ref = cell.get("r")
            if cell_ref is None or not re.fullmatch(r"[A-Z]{1,3}[0-9]{1,7}", cell_ref):
                fail(f"linha {number}: célula sem referência (atributo r)")
            col = column_index(cell_ref)
            if col >= MAX_COLS:
                continue
            value = cell_value(cell, strings, dates, f"linha {number}, coluna {column_letter(col)}")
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


def inside_git_work_tree(path):
    current = os.path.realpath(path)
    while True:
        if os.path.lexists(os.path.join(current, ".git")):
            return True
        parent = os.path.dirname(current)
        if parent == current:
            return False
        current = parent


def prepare_out_dir(out_dir):
    if inside_git_work_tree(out_dir):
        fail("a pasta de saída está dentro de um repositório git; use uma pasta privada fora dele (ex.: ~/private/dryruns/...)")
    if os.path.islink(out_dir):
        fail("a pasta de saída é um link simbólico")
    if not os.path.exists(out_dir):
        os.makedirs(out_dir, mode=0o700)
    info = os.lstat(out_dir)
    if not stat.S_ISDIR(info.st_mode):
        fail("a pasta de saída não é uma pasta")
    if info.st_uid != os.geteuid():
        fail("a pasta de saída pertence a outro usuário")
    if info.st_mode & 0o077:
        os.chmod(out_dir, 0o700)


def open_private(path, exclusive=False):
    flags = os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW | (os.O_EXCL if exclusive else os.O_TRUNC)
    try:
        descriptor = os.open(path, flags, 0o600)
    except OSError as error:
        fail(f"{path}: não foi possível criar com segurança ({error.strerror}); é um link simbólico?")
    info = os.fstat(descriptor)
    if info.st_uid != os.geteuid() or not stat.S_ISREG(info.st_mode):
        os.close(descriptor)
        fail(f"{path}: arquivo de outro usuário ou que não é arquivo comum")
    os.fchmod(descriptor, 0o600)
    return io.open(descriptor, "w", newline="", encoding="utf-8")


def slug(name):
    plain = unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode().lower()
    return re.sub(r"[^a-z0-9]+", "_", plain).strip("_")


def norm_header(text):
    plain = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode().upper()
    return re.sub(r"\s+", " ", plain).strip()


def defuse(value):
    if value.startswith(FORMULA_START):
        try:
            Decimal(value)
        except InvalidOperation:
            return "'" + value
    return value


def write_raw(sheets, out_dir):
    used = set()
    for name, rows in sheets.items():
        width = max((max(cells) + 1 for cells in rows.values()), default=0)
        key = slug(name) or "aba"
        if key in used:
            fail(f"duas abas geram o mesmo arquivo raw_{key}.csv; renomeie uma delas")
        used.add(key)
        target = os.path.join(out_dir, f"raw_{key}.csv")
        with open_private(target) as handle:
            writer = csv.writer(handle)
            writer.writerow(["row"] + [column_letter(i) for i in range(width)])
            for number in sorted(rows):
                writer.writerow([number] + [defuse(rows[number].get(i, "")) for i in range(width)])
        print(f"{target}: {len(rows)} linhas")


TABS = {
    "CONTRATOS VENDA": (
        "contratos_venda.csv",
        [
            ("codigo", "CONTRATO", "text"),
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
        lambda row: bool(row["codigo"] and row["sacas"]),
        None,
    ),
    "SAIDA": (
        "saida.csv",
        [
            ("data", "DATA", "date"),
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
        lambda row: bool(row["data"] and row["ticket"]),
        lambda row: bool(row["data"] or row["ticket"] or row["contrato"]) and not (row["data"] and row["ticket"]),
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
        lambda row: bool(row["data"] and row["contrato"]),
        None,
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
        number = bounded_number(value)
        if number is None:
            fail(f"{where}: número inválido ou grande demais")
        return plain_number(number)
    if kind == "ticket":
        if not re.fullmatch(r"\d{1,9}", value):
            fail(f"{where}: ticket deve ter só dígitos")
        return value
    return value[:200]


def write_normalized(sheets, out_dir):
    outputs = []
    for tab, (file_name, columns, keep, broken) in TABS.items():
        rows = sheets[tab]
        headers = {norm_header(text): col for col, text in rows.get(1, {}).items()}
        positions = []
        for field, header, kind in columns:
            if header not in headers:
                fail(f"aba {tab}: coluna {header} não encontrada")
            positions.append((field, headers[header], kind))
        records = []
        incomplete = []
        skipped = 0
        for number in sorted(rows):
            if number == 1:
                continue
            raw = {field: rows[number].get(col, "").strip() for field, col, _ in positions}
            if broken is not None and broken(raw):
                incomplete.append(number)
                continue
            if not keep(raw):
                skipped += 1
                continue
            records.append([number] + [typed(raw[field], kind, f"{tab} linha {number}, {field}") for field, _, kind in positions])
        if incomplete:
            fail(f"aba {tab}: linhas sem data ou sem ticket: {', '.join(map(str, incomplete))}; corrija a planilha")
        outputs.append((file_name, ["linha"] + [field for field, _, _ in positions], records, skipped))
    for file_name, header, records, skipped in outputs:
        target = os.path.join(out_dir, file_name)
        with open_private(target) as handle:
            writer = csv.writer(handle)
            writer.writerow(header)
            writer.writerows(records)
        print(f"{target}: {len(records)} linhas ({skipped} linhas de texto ou vazias ignoradas)")
    for file_name, header, hint in (
        ("pagamentos_agregados.csv", AGGREGATED_HEADER, "preencha quando chegar a lista de cargas"),
        ("mapa_contratos.csv", MAP_HEADER, "preencha só se o RC-1 disser que um contrato não foi achado"),
    ):
        target = os.path.join(out_dir, file_name)
        if not os.path.lexists(target):
            with open_private(target, exclusive=True) as handle:
                csv.writer(handle).writerow(header)
            print(f"{target}: criado vazio (só o cabeçalho); {hint}")


def main(argv):
    raw = "--raw" in argv
    args = [a for a in argv if a != "--raw"]
    if len(args) != 2:
        fail(__doc__)
    source, out_dir = args
    prepare_out_dir(out_dir)
    archive = open_workbook(source)
    strings = shared_strings(archive)
    dates = date_styles(archive)
    paths = sheet_paths(archive)
    if raw:
        write_raw({name: read_sheet(archive, path, strings, dates) for name, path in paths}, out_dir)
        return
    wanted = {}
    for name, path in paths:
        key = norm_header(name)
        if key in TABS:
            if key in wanted:
                fail(f"aba {key} aparece duas vezes")
            wanted[key] = read_sheet(archive, path, strings, dates)
    for tab in TABS:
        if tab not in wanted:
            fail(f"aba {tab} não encontrada")
    write_normalized(wanted, out_dir)


if __name__ == "__main__":
    main(sys.argv[1:])
