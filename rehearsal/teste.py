"""Proves consulta-1230.sql on 0198102c and on 53e2467f, with invented data. Cloud only; no build: the versions' own
migrations are applied to an empty PostgreSQL. Run at the root of the repository, with the .sql in this file's folder."""
import hashlib
import re
import subprocess
import time
import uuid
from pathlib import Path

OLD = "0198102c1d61193ff5c8ef08ee2ec75704d167cd"
NEW = "53e2467f23ed5d46010dc91ffa304d75de8517a4"
IMAGE = "postgres:16-bookworm"
QUERY = (Path(__file__).resolve().parent / "consulta-1230.sql").read_text()


def run(*args, text=None):
    done = subprocess.run(args, input=text, capture_output=True, text=True)
    if done.returncode:
        raise SystemExit(f"FAILED {' '.join(args[:9])}\n{done.stdout[-1500:]}\n{done.stderr[-3000:]}")
    return done.stdout


def psql(text, *more, user="postgres"):
    return run("docker", "exec", "-i", "consulta", "psql", "-X", "-q", "-v", "ON_ERROR_STOP=1", "-h", "127.0.0.1",
               "-U", user, "-d", "postgres", *more, text=text)


def migrations(version):
    found = {}
    for schema in ("weighing", "inventory", "finance"):
        folder = f"backend/crates/{schema}/migrations/"
        for path in run("git", "ls-tree", "--name-only", version, folder).split():
            if path.endswith(".up.sql"):
                found[path] = run("git", "show", f"{version}:{path}")
    return found


def apply(files):
    for path, text in files.items():
        psql(text, *([] if text.startswith("-- no-transaction") else ["-1"]))
    print(f"{len(files)} migrations applied")


def u(name):
    return str(uuid.UUID(hashlib.md5(name.encode()).hexdigest()))


def dump():
    text = run("docker", "exec", "consulta", "pg_dump", "-U", "postgres", "postgres")
    kept = [line for line in text.split("\n") if not line.startswith(("\\restrict", "\\unrestrict"))]
    return hashlib.sha256("\n".join(kept).encode()).hexdigest()


def consult():
    """The sections of the answer, run by a role that only reads, with the whole database equal before and after."""
    before = dump()
    out = psql(QUERY, "-At", user="leitura")
    assert dump() == before, "the query changed the database"
    parts = re.split(r"^== (A|B|C) (count|rows).*\n|^== END\n", out, flags=re.M)
    assert out.endswith("== END\n") and len(parts) == 22, out
    return {(parts[i], parts[i + 1]): [tuple(line.split("|")) for line in parts[i + 2].splitlines()]
            for i in range(1, 19, 3)}


def same(what, came, expected):
    assert came == expected, f"{what}\n came     {came}\n expected {expected}"
    print(f"OK {what}")


E1, DAY = u("company"), "2026-03-10 15:00+00"


def contract(name, kind, quantity, value=None):
    return ("INSERT INTO finance.contracts (id, company_id, kind, partner_id, product_id, harvest_id, quantity, "
            "agreed_value, pricing, price_per_sack, payment_modality, delivery_from, delivery_until, created_at, number) "
            f"VALUES ('{u(name)}', '{E1}', '{kind}', '{u('p')}', '{u('g')}', '{u('h')}', {quantity or 'NULL'}, "
            f"{value or 'NULL'}, 'fixed', 12000, 'on_delivery', '2026-01-01', '2026-12-31', '{DAY}', "
            f"'{'Nome Inventado' if name == 'CC' else '00' + str(ord(name[1])) + '/2026'}');")


def movement(name, kind, origin, origin_id, day=DAY, purpose="NULL"):
    return ("INSERT INTO inventory.movements (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, "
            f"created_at) VALUES ('{u(name)}', '{E1}', '{kind}', '{origin}', '{u(origin_id)}', {purpose}, '{DAY}', '{day}');")


def sale(name, status, shares, undone=None):
    grams = sum(kg for _, kg in shares) * 1000 or 1_000_000
    first = f"'{u(shares[0][0])}'" if len(shares) == 1 else "NULL"
    text = ("INSERT INTO finance.sales (id, company_id, movement_id, movement_kind, ticket_id, product_id, quantity, "
            "sold_on, occurred_at, contract_id, status, created_at) "
            f"VALUES ('{u(name)}', '{E1}', '{u('m' + name)}', 'exit', '{u('t' + name)}', '{u('g')}', {grams}, "
            f"'2026-03-10', '{DAY}', {first}, '{status}', '{DAY}');"
            + movement("m" + name, "exit", "ticket", "t" + name))
    for n, (where, kg) in enumerate(shares, 1):
        text += ("INSERT INTO finance.sale_allocations (id, company_id, sale_id, contract_id, quantity, position, "
                 f"created_at) VALUES ('{u(name + where)}', '{E1}', '{u(name)}', '{u(where)}', {kg * 1000}, {n}, '{DAY}');")
    return text + (movement("r" + name, "reversal", "reversal", "m" + name, undone) if undone else "")


def bill(name, kind, origin, origin_id, amount, settled, payments):
    """payments: (cents, day of the reversal or None)."""
    text = ("INSERT INTO finance.titles (id, company_id, kind, partner_id, description, category_id, origin, origin_id, "
            f"created_at) VALUES ('{u(name)}', '{E1}', '{kind}', '{u('p')}', 'Conta inventada', '{u('k')}', '{origin}', "
            f"'{origin_id}', '{DAY}'); INSERT INTO finance.installments (title_id, number, due_on, amount, settled, "
            f"company_id) VALUES ('{u(name)}', 1, '2026-04-10', {amount}, {settled}, '{E1}');")
    for n, (cents, reversed_at) in enumerate(payments):
        gone = f"'{reversed_at}'" if reversed_at else "NULL"
        text += ("INSERT INTO finance.settlements (id, company_id, title_id, installment_number, account_id, amount, "
                 f"interest, discount, settled_on, created_at, deleted_at) VALUES ('{u(name + str(n))}', '{E1}', "
                 f"'{u(name)}', 1, '{u('a')}', {cents}, 0, 0, '2026-03-11', '{DAY}', {gone});")
    return text


def ticket(name, gross, scale="scale", direction="inbound", removed="NULL", day=DAY):
    return ("INSERT INTO weighing.tickets (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg, "
            "gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint, created_at, deleted_at) "
            f"VALUES ('{u(name)}', '{E1}', '{u(scale)}', '{name}', '{name}', '{direction}', 20000, {gross}, '{day}', "
            f"'{day}', 'x', '{day}', {removed});")


# The rows stand alone (no partner, product, category or account row): only the foreign keys and triggers are off;
# every check, not null and unique key of the version still holds.
ALONE = "SET session_replication_role = replica;"
DATA = ALONE + "".join((
    contract("CA", "sale", 100_000_000), contract("CC", "purchase", 60_000_000), contract("CN", "sale", 50_000_000),
    contract("CV", "sale", None, 9_000_000),
    sale("S1", "pending", [("CA", 30_000)]),
    sale("S2", "reverted", [("CA", 20_000)], "2026-03-12 01:00+00"),
    sale("S3", "reverted", [], "2026-03-12 15:00+00"),
    sale("S4", "reverted", [], "2026-03-12 15:00+00"),
    sale("S5", "reverted", [("CV", 7_000)], "2026-03-12 15:00+00"),
    sale("S6", "canceled", [("CN", 5_000)], "2026-03-12 15:00+00"),
    sale("S7", "pending", [("CN", 6_000)]),
    "INSERT INTO finance.purchases (id, company_id, producer_id, product_id, quantity, purchased_on, contract_id, status, "
    f"created_at) VALUES ('{u('P1')}', '{E1}', '{u('p')}', '{u('g')}', 60000000, '2026-03-10', '{u('CC')}', 'reverted', "
    f"'{DAY}'); INSERT INTO finance.purchase_items (purchase_id, line, quantity) VALUES ('{u('P1')}', 1, 60000000);",
    movement("mP1", "transfer", "purchase", "P1", purpose="'purchase'"),
    movement("rP1", "reversal", "reversal", "mP1", "2026-03-15 15:00+00"),
    "INSERT INTO finance.input_purchases (id, company_id, supplier_id, purchased_on, category_id, status, created_at) "
    f"VALUES ('{u('I1')}', '{E1}', '{u('p')}', '2026-03-10', '{u('k')}', 'reverted', '{DAY}');",
    movement("mI1", "entry", "input_purchase", "I1"),
    movement("rI1", "reversal", "reversal", "mI1", "2026-03-16 15:00+00"),
    bill("B2", "receivable", "sale", u("S2"), 100_000, 0, [(40_000, "2026-03-20 15:00+00")]),
    bill("BP", "payable", "purchase", u("P1"), 80_000, 60_000, [(60_000, None), (20_000, "2026-03-21 15:00+00")]),
    bill("BI", "payable", "input_purchase", u("I1"), 5_050, 0, [(5_050, "2026-03-22 15:00+00")]),
    bill("B3", "receivable", "sale", u("S3"), 100_000, 40_000, [(40_000, None)]),
    bill("B4", "receivable", "sale", u("S4"), 100_000, 100_000, [(90_000, "2026-03-20 15:00+00"), (100_000, None)]),
    bill("B1", "receivable", "sale", u("S1"), 100_000, 0, [(40_000, "2026-03-20 15:00+00")]),
    "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at, kind) VALUES "
    f"('{u('scale')}', '{E1}', 'Balança', '{u('w')}', '{DAY}', 'scale'), "
    f"('{u('hand')}', '{E1}', 'Manual', '{u('w')}', '{DAY}', 'manual');",
    ticket("101", 100_001, day="2026-03-11 15:00+00"),
    ticket("M-1", 120_000, "hand", "outbound", "'2026-03-13 15:00+00'"),
    ticket("103", 100_000), ticket("104", 45_000),
    "INSERT INTO weighing.ticket_corrections (ticket_id, corrected_at, reason, fields, source) VALUES "
    f"('{u('101')}', '2026-03-12 15:00+00', 'x', ARRAY['gross_weight_kg'], 'user'), "
    f"('{u('M-1')}', '2026-03-12 15:00+00', 'x', ARRAY['tractor_plate'], 'user');",
    f"INSERT INTO weighing.ticket_stock (ticket_id, stock_status) VALUES ('{u('101')}', 'awaiting_links'), "
    f"('{u('M-1')}', 'reverted');",
    "INSERT INTO weighing.ticket_scale_removals (id, ticket_id, status, detected_at, created_at) VALUES "
    f"('{u('v')}', '{u('101')}', 'open', '{DAY}', '{DAY}');",
))


def load_row(where, number, kind, load, name, ticket_id, day, kg, agreed, stored, recalculated):
    return (E1, u(where), number, kind, "f", load, u(name), ticket_id, day, *(f"{n}.000" for n in (
        kg, agreed, stored, recalculated, max(agreed - stored, 0), max(agreed - recalculated, 0), stored - recalculated)))


ROWS_C = [
    (E1, "input_purchase", u("I1"), u("BI"), "payable", "50.50", "0.00", "50.50", "50.50", "2026-03-16", "2026-03-22"),
    (E1, "purchase", u("P1"), u("BP"), "payable", "800.00", "600.00", "200.00", "200.00", "2026-03-15", "2026-03-21"),
    (E1, "sale", u("S2"), u("B2"), "receivable", "1000.00", "0.00", "1000.00", "400.00", "2026-03-11", "2026-03-20"),
]
EXPECTED = {
    ("A", "count"): [("2", "2")],
    ("A", "rows"): [
        load_row("CC", "-", "purchase", "purchase", "P1", "-", "2026-03-15", 60_000, 60_000, 60_000, 0),
        load_row("CA", "0065/2026", "sale", "sale", "S2", u("tS2"), "2026-03-11", 20_000, 100_000, 50_000, 30_000)],
    ("B", "count"): [("2",)],
    ("B", "rows"): [
        (E1, u("101"), "101", "2026-03-11", "inbound", "100001", "20000", "80001", "scale", "2026-03-12",
         "awaiting_links", "-", "open"),
        (E1, u("M-1"), "M-1", "2026-03-10", "outbound", "120000", "20000", "100000", "by hand", "-", "reverted",
         "2026-03-13", "-")],
    ("C", "count"): [("3", "1000.00", "250.50")],
    ("C", "rows"): ROWS_C,
}


def main():
    code = re.sub(r"--.*|'[^']*'", "", QUERY)
    assert QUERY.startswith("BEGIN TRANSACTION READ ONLY") and QUERY.endswith("ROLLBACK;\n")
    assert not re.search(r"\b(insert|update|delete|merge|truncate|create|alter|drop|grant|call|do|copy|nextval|setval|"
                         r"commit|lock|notify|refresh)\b", code, re.I), "a word that writes"
    assert set(re.findall(r"\\\w+|\\!", code)) == {"\\set", "\\pset", "\\gset", "\\echo"}
    run("docker", "run", "-d", "--rm", "--name", "consulta", "-e", "POSTGRES_HOST_AUTH_METHOD=trust", IMAGE)
    try:
        for _ in range(60):  # by TCP: the image's first, temporary server listens only on the socket
            if subprocess.run(["docker", "exec", "consulta", "pg_isready", "-h", "127.0.0.1"],
                              capture_output=True).returncode == 0:
                break
            time.sleep(1)
        psql("CREATE SCHEMA weighing; CREATE SCHEMA inventory; CREATE SCHEMA finance; "
             "CREATE ROLE leitura LOGIN; GRANT pg_read_all_data TO leitura;")
        old, new = migrations(OLD), migrations(NEW)
        assert all(new.get(path) == text for path, text in old.items()), "a migration of the old version changed"
        apply(old)
        psql(DATA, "-1")
        same("0198102c: the three queries, and nothing changed", consult(), EXPECTED)
        apply({path: text for path, text in new.items() if path not in old})
        same("53e2467f, on the same data: the same answer, and nothing changed", consult(), EXPECTED)

        psql(ALONE + contract("CB", "sale", 40_000_000)
             + sale("S8", "reverted", [("CA", 10_000), ("CB", 15_000)], "2026-03-25 15:00+00")
             + bill("B8", "receivable", "sale_allocation", u("S8CA"), 70_000, 0, [(70_000, "2026-03-26 15:00+00")])
             + "".join(ticket(f"x{n}", 150_000) for n in range(60)), "-1")
        came = consult()
        same("53e2467f: a sale split between two contracts", (came["A", "count"], sorted(came["A", "rows"][:2])), (
            [("4", "3")], sorted((
                load_row("CA", "0065/2026", "sale", "sale", "S8", u("tS8"), "2026-03-25", 10_000, 100_000, 60_000, 30_000),
                load_row("CB", "0066/2026", "sale", "sale", "S8", u("tS8"), "2026-03-25", 15_000, 40_000, 15_000, 0)))))
        same("53e2467f: the bill of one part of it", (came["C", "count"], came["C", "rows"]), (
            [("4", "1700.00", "250.50")], [(E1, "sale", u("S8"), u("B8"), "receivable", "700.00", "0.00", "700.00",
                                            "700.00", "2026-03-25", "2026-03-26"), *ROWS_C]))
        same("62 tickets counted, 50 shown", (came["B", "count"], len(came["B", "rows"])), ([("62",)], 50))
        print("ALL OK")
    finally:
        subprocess.run(["docker", "rm", "-f", "consulta"], capture_output=True)


if __name__ == "__main__":
    main()
