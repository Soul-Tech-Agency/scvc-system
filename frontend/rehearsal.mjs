import { execFileSync, spawn } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { appendFileSync, existsSync, openSync, readFileSync, writeFileSync } from "node:fs";
import { chromium } from "@playwright/test";

const { OLD_APP, NEW_APP, OLD_WEB, NEW_WEB, STATE_DIR, OUT, PG_CONTAINER } = process.env;
const API = "http://localhost:8080";
const ORIGIN = "http://localhost:3100";
const LOG = `${OUT}/api.log`;
const PG = "postgres://postgres:ci-only@127.0.0.1:5432";
const KEYS = { AUTH_CODE_SECRET: randomBytes(48).toString("base64"), CERTIFICATE_KEY: randomBytes(32).toString("base64") };
writeFileSync(`${process.env.RUNNER_TEMP}/keys`, Object.values(KEYS).join("\n") + "\n");
writeFileSync(LOG, "");

const report = { checks: [], facts: {} };
let failed = 0;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
function check(name, ok, detail = "") {
  if (!ok) failed += 1;
  report.checks.push({ name, ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"} | ${name} | ${detail}`);
  writeFileSync(`${OUT}/report.json`, JSON.stringify(report, null, 1));
  appendFileSync(process.env.GITHUB_STEP_SUMMARY, `| ${name} | ${ok ? "pass" : "**FAIL**"} | ${String(detail).replaceAll("|", "/").slice(0, 600)} |\n`);
}
appendFileSync(process.env.GITHUB_STEP_SUMMARY, "| Step | Result | Detail |\n|---|---|---|\n");

const brasilia = (ms) => new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date(ms));
const today = brasilia(Date.now());
const plus = (days) => new Date(Date.parse(`${today}T12:00:00Z`) + days * 86_400_000).toISOString().slice(0, 10);
function setClock(utc) {
  execFileSync("sudo", ["date", "--utc", "--set", utc], { stdio: "ignore" });
  console.log(`clock: ${new Date().toISOString()}`);
}

const docker = (args, options = {}) => execFileSync("docker", ["exec", "-i", PG_CONTAINER, ...args], { maxBuffer: 1 << 30, ...options });
const sql = (db, text) => docker(["psql", "-U", "postgres", "-d", db, "-XqAt", "-v", "ON_ERROR_STOP=1", "-F", "\t"], { input: text }).toString().trim();
const rows = (db, text) => sql(db, text).split("\n").filter(Boolean).map((line) => line.split("\t"));

const ansi = new RegExp(`${String.fromCharCode(27)}\\[[0-9;]*m`, "g");
const logText = () => readFileSync(LOG, "utf8").replace(ansi, "");

async function startApi(binary, db) {
  const from = readFileSync(LOG, "utf8").length;
  const fd = openSync(LOG, "a");
  const begun = performance.now();
  const child = spawn(binary, [], {
    cwd: STATE_DIR,
    stdio: ["ignore", fd, fd],
    env: { PATH: process.env.PATH, HOME: process.env.HOME, DATABASE_URL: `${PG}/${db}`, BIND_ADDRESS: "127.0.0.1:8080", APP_ENV: "development", APP_NAME: "SCVC", ALLOWED_ORIGINS: ORIGIN, RUST_LOG: "info", ...KEYS },
  });
  const ended = new Promise((resolve) => child.once("exit", (code) => resolve(code)));
  let code = null;
  ended.then((value) => (code = value ?? "signal"));
  while (code === null && performance.now() - begun < 120_000) {
    const up = await fetch(`${API}/health`).then((answer) => answer.ok, () => false);
    if (up) return { up: true, ms: Math.round(performance.now() - begun), startedAt: performance.now(), stop: async () => { child.kill("SIGTERM"); const stopping = performance.now(); await ended; return Math.round(performance.now() - stopping); } };
    await sleep(50);
  }
  child.kill("SIGKILL");
  return { up: false, code, log: readFileSync(LOG, "utf8").slice(from).replace(ansi, "") };
}

async function startWeb(dir) {
  const child = spawn("node_modules/.bin/next", ["start", "--port", "3100"], { cwd: dir, stdio: "ignore", env: { ...process.env, NEXT_PUBLIC_API_URL: API } });
  const ended = new Promise((resolve) => child.once("exit", resolve));
  for (let attempt = 0; attempt < 120; attempt += 1) {
    const up = await fetch(ORIGIN, { redirect: "manual" }).then(() => true, () => false);
    if (up) return async () => { child.kill("SIGTERM"); await ended; };
    await sleep(500);
  }
  throw new Error(`the web of ${dir} did not start`);
}

async function call(person, company, method, path, body) {
  for (let attempt = 0; ; attempt += 1) {
    const answer = await fetch(`${API}${path}`, {
      method,
      headers: { Origin: ORIGIN, ...(body === undefined ? {} : { "Content-Type": "application/json" }), ...(person?.cookie ? { Cookie: person.cookie } : {}), ...(company ? { "X-Company-Id": company } : {}) },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    if (answer.status === 429 && attempt < 6) { await answer.text(); await sleep(15_000); continue; }
    const text = await answer.text();
    let json = null;
    try { json = JSON.parse(text); } catch { json = text ? { raw: text.length } : null; }
    return { status: answer.status, json, cookies: answer.headers.getSetCookie() };
  }
}
async function must(person, company, method, path, body) {
  const answer = await call(person, company, method, path, body);
  if (answer.status >= 300) throw new Error(`${method} ${path}: ${answer.status} ${JSON.stringify(answer.json)}`);
  return answer.json?.data;
}
async function until(what, task, seconds = 30) {
  let last;
  for (let attempt = 0; attempt < seconds * 2; attempt += 1) {
    try { const value = await task(); if (value) return value; } catch (error) { last = error; }
    await sleep(500);
  }
  throw new Error(`${what}: ${last?.message ?? "never"}`);
}

function digit(digits) {
  const sum = [...digits].reduce((total, one, index) => total + Number(one) * (digits.length + 1 - index), 0) % 11;
  return sum < 2 ? 0 : 11 - sum;
}
function document() {
  const base = String(Math.floor(Math.random() * 899_999_999) + 100_000_000);
  const first = digit(base);
  return `${base}${first}${digit(`${base}${first}`)}`;
}
const phone = () => `+55149${String(Math.floor(Math.random() * 100_000_000)).padStart(8, "0")}`;

const codes = (id, purpose) => [...logText().matchAll(new RegExp(`user_id=${id} purpose=${purpose} code="(\\d{6})"`, "g"))].map((match) => match[1]);
async function openSession(person, code) {
  const answer = await call(null, null, "POST", "/auth/sessions", { contact: person.email, code });
  if (answer.status !== 201) throw new Error(`session of ${person.label}: ${answer.status} ${JSON.stringify(answer.json)}`);
  return answer.cookies.find((one) => one.startsWith("session=")).split(";")[0];
}
async function newPerson(label) {
  const person = { label, name: `Pessoa ${label}`, email: `${label.toLowerCase()}@example.com` };
  person.id = (await must(null, null, "POST", "/users", { name: person.name, document: document(), email: person.email, phone: phone(), confirmation_channel: "email" })).id;
  const code = await until("sign-up code", () => codes(person.id, "sign_up").at(-1));
  person.cookie = await openSession(person, code);
  return person;
}
async function logInAgain(person) {
  const seen = codes(person.id, "login").length;
  const asked = await call(null, null, "POST", "/auth/codes", { contact: person.email });
  if (asked.status !== 202) throw new Error(`code: ${asked.status}`);
  const code = await until("login code", () => codes(person.id, "login")[seen]);
  return { ...person, cookie: await openSession(person, code) };
}

const listTables = (db) => rows(db, "SELECT schemaname || '.' || tablename FROM pg_tables WHERE schemaname NOT IN ('pg_catalog','information_schema') ORDER BY 1").map(([name]) => name);
function columnsOf(db) {
  const found = {};
  for (const [table, column] of rows(db, "SELECT table_schema || '.' || table_name, column_name FROM information_schema.columns WHERE table_schema NOT IN ('pg_catalog','information_schema') ORDER BY 1, ordinal_position")) (found[table] ??= []).push(column);
  return found;
}
function snapshot(db, shape) {
  const quoted = (name) => name.split(".").map((part) => `"${part}"`).join(".");
  const text = Object.entries(shape).map(([table, columns]) => `SELECT '${table}', count(*), coalesce(md5(string_agg(r, E'\\n' ORDER BY r)), '-') FROM (SELECT ROW(${columns.map((one) => `t."${one}"`).join(", ")})::text AS r FROM ${quoted(table)} t) s;`).join("\n");
  return Object.fromEntries(rows(db, text).map(([table, count, sum]) => [table, `${count}:${sum}`]));
}
const changed = (before, after) => Object.keys(before).filter((key) => before[key] !== after[key]);

const paths = JSON.parse(readFileSync("rehearsal-paths.json", "utf8"));
const RECORDS = ["/request-records", "/change-records", "/auth/sessions"];
async function readAll(people) {
  const out = {};
  for (const [person, company, tag] of people) {
    for (const path of paths) {
      if (RECORDS.includes(path.split("?")[0])) continue;
      const answer = await call(person, company, "GET", path);
      out[`${tag} ${path}`] = { status: answer.status, json: answer.json };
    }
  }
  return out;
}
function differences(before, after, path = "") {
  if (before === null || typeof before !== "object") return Object.is(before, after) ? [] : [`${path}: ${JSON.stringify(before)} -> ${JSON.stringify(after)}`.slice(0, 220)];
  if (after === null || typeof after !== "object") return [`${path}: object -> ${JSON.stringify(after)}`];
  if (Array.isArray(before) && before.length !== after.length) return [`${path}: ${before.length} items -> ${after.length}`];
  return Object.keys(before).filter((key) => key !== "evaluated_at" && key !== "server_time").flatMap((key) => (key in after ? differences(before[key], after[key], `${path}/${key}`) : [`${path}/${key}: gone`]));
}
function compareAnswers(before, after) {
  return Object.keys(before).flatMap((key) => differences(before[key], after[key], key));
}

async function screen(browser, person, company, path, expected) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, locale: "pt-BR", timezoneId: "America/Sao_Paulo" });
  await context.addCookies([{ name: "session", value: person.cookie.slice("session=".length), domain: "localhost", path: "/", httpOnly: true, secure: true, sameSite: "Lax" }]);
  await context.addInitScript((id) => { localStorage.setItem("active_company_id", id); sessionStorage.setItem("active_company_id", id); }, company);
  const page = await context.newPage();
  await page.goto(`${ORIGIN}${path}`);
  const missing = [];
  for (const text of expected) {
    await page.locator("main").getByText(text, { exact: false }).filter({ visible: true }).first().waitFor({ timeout: 20_000 }).catch(() => missing.push(text));
  }
  await page.waitForTimeout(1_500);
  const shown = (await page.locator("main").innerText()).replace(/\s+/g, " ");
  await context.close();
  return { missing, shown };
}
const money = (cents) => `${new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2 }).format(cents / 100)}`;

console.log("== Data created through the API of the production version");
sql("postgres", "CREATE DATABASE scvc");
setClock(`${plus(-10)} 12:00:00`);
let api = await startApi(OLD_APP, "scvc");
if (!api.up) throw new Error(`the old API did not start: ${api.log.slice(-2000)}`);

const people = {};
for (const label of ["DonoUm", "DonoDois", "Autorizado", "Restrito", "SemPermissao", "Desligado", "Readicionado", "SaiHoje", "Recontratado", "Socio", "Ativo"]) people[label] = await newPerson(label);
const { DonoUm, DonoDois, Autorizado, Restrito, SemPermissao, Desligado, Readicionado, SaiHoje, Recontratado, Socio, Ativo } = people;

async function company(owner, name, kind) {
  const answer = await until(`company ${name}`, async () => must(owner, null, "POST", "/companies", { name, document: document(), kind }));
  return answer.id;
}
const one = await company(DonoUm, "Cerealista Ensaio", "grain_merchant");
const two = await company(DonoDois, "Fazenda Ensaio", "farm");

const every = (await must(DonoUm, one, "GET", "/permissions"));
const catalogue = [...new Set(JSON.stringify(every).match(/"[a-z_]+:[a-z_]+"/g).map((code) => code.slice(1, -1)))];
const member = (companyId, owner, person, role, permissions) => until(`member ${person.label}`, () => must(owner, companyId, "POST", "/members", { contact: person.email, role, ...(role === "owner" ? {} : { permissions }) }).then((data) => data ?? true));
await member(one, DonoUm, Autorizado, "restricted", catalogue.filter((code) => code.endsWith(":read") && !code.startsWith("shareholder") && !code.startsWith("camera")));
await member(one, DonoUm, Restrito, "restricted", ["account:read"]);
await member(one, DonoUm, SemPermissao, "restricted", []);
for (const person of [Desligado, Readicionado, SaiHoje, Recontratado, Ativo]) await member(one, DonoUm, person, "restricted", ["account:read", "title:read"]);
await member(one, DonoUm, Socio, "owner");
await member(two, DonoDois, Desligado, "restricted", ["account:read"]);

async function soft(name, task) {
  try { return await task(); } catch (error) { check(`Data: ${name}`, false, error.message); return undefined; }
}
async function partnerOf(owner, companyId, name, types) {
  return (await must(owner, companyId, "POST", "/partners", { name, document: document(), types, phone: phone() })).id;
}
const categories = {};
const accounts = {};
const titles = {};
for (const [companyId, owner, tag] of [[one, DonoUm, "one"], [two, DonoDois, "two"]]) {
  categories[tag] = {
    out: (await must(owner, companyId, "POST", "/categories", { name: "Despesas do ensaio", kind: "expense" })).id,
    in: (await must(owner, companyId, "POST", "/categories", { name: "Receitas do ensaio", kind: "income" })).id,
    pay: (await must(owner, companyId, "POST", "/categories", { name: "Salários do ensaio", kind: "expense" })).id,
  };
  accounts[tag] = [
    (await must(owner, companyId, "POST", "/accounts", { name: "Caixa ensaio", kind: "cash", opening_balance: 5_000_000, opening_on: plus(-60) })).id,
    (await must(owner, companyId, "POST", "/accounts", { name: "Banco ensaio", kind: "bank", bank: { bank_code: "001", branch: "1", number: tag === "one" ? "12-3" : "45-6" }, opening_balance: 12_345_678, opening_on: plus(-60) })).id,
  ];
  titles[tag] = [];
  const supplier = await partnerOf(owner, companyId, "Fornecedor Ensaio", ["supplier"]);
  const buyer = await partnerOf(owner, companyId, "Comprador Ensaio", ["customer"]);
  for (let index = 0; index < (tag === "one" ? 120 : 30); index += 1) {
    const kind = index % 3 === 0 ? "receivable" : "payable";
    const title = await must(owner, companyId, "POST", "/titles", { kind, description: `Título ${index + 1}`, category_id: kind === "payable" ? categories[tag].out : categories[tag].in, partner_id: kind === "payable" ? supplier : buyer, installments: [{ due_on: plus((index % 40) - 20), amount: 10_007 + index * 131 }, { due_on: plus((index % 40) + 10), amount: 5_003 + index * 17 }] });
    titles[tag].push(title);
    if (index % 4 === 0) await must(owner, companyId, "POST", "/settlements", { title_id: title.id, version: title.version, installment_number: 1, account_id: accounts[tag][index % 2], amount: 10_007 + index * 131, interest: 0, discount: 0, settled_on: plus(-11) });
    if (index % 10 === 1) await must(owner, companyId, "POST", "/settlements", { title_id: title.id, version: title.version, installment_number: 1, account_id: accounts[tag][0], amount: 1_000, interest: 7, discount: 0, settled_on: plus(-12) });
  }
}

const employees = {};
const partner = (name, types) => partnerOf(DonoUm, one, name, types);
const hire = async (partnerId, userId, admittedOn) => (await must(DonoUm, one, "POST", "/employees", { partner_id: partnerId, kind: "registered", job_title: "Operador", admitted_on: admittedOn, salary: 250_000, salary_category_id: categories.one.pay, ...(userId ? { user_id: userId } : {}) })).id;
const partners = {};
for (const [label, person] of Object.entries({ Desligado, Readicionado, SaiHoje, Recontratado, Socio, Ativo, SemAcesso: null })) {
  partners[label] = await partner(`Funcionário ${label}`, ["employee"]);
  employees[label] = await hire(partners[label], person?.id, plus(-100));
}
const terminate = (label, day) => must(DonoUm, one, "POST", `/employees/${employees[label]}/terminate`, { terminated_on: day });
for (const label of ["Desligado", "Readicionado", "Recontratado", "Socio", "SemAcesso"]) await terminate(label, plus(-5));
await terminate("SaiHoje", today);
employees.Recontratado2 = await hire(partners.Recontratado, Recontratado.id, plus(-4));
const payroll = await soft("payroll title", () => must(DonoUm, one, "POST", "/employee-payments", { employee_id: partners.Ativo, kind: "advance", amount: 45_600, category_id: categories.one.pay, due_on: plus(5), reference_month: today.slice(0, 7) }));
await soft("paid payroll title", () => must(DonoUm, one, "POST", "/employee-payments", { employee_id: partners.Ativo, kind: "advance", amount: 12_300, category_id: categories.one.pay, reference_month: today.slice(0, 7), paid_from: { account_id: accounts.one[0], settled_on: plus(-11) } }));

const soy = (await must(DonoUm, one, "POST", "/products", { name: "Soja ensaio", category: "grain", subcategory: "soybean", unit: "kilogram" })).id;
const harvest = (await must(DonoUm, one, "POST", "/harvests", { crop: "soybean", name: "Soja ensaio", starts_on: plus(-90), ends_on: plus(120) })).id;
await soft("stock entry", () => must(DonoUm, one, "POST", "/movements", { kind: "entry", lines: [{ product_id: soy, harvest_id: harvest, quantity: 90_000_000 }] }));
const producer = await partner("Produtor Ensaio", ["producer"]);
const customer = await partner("Cliente Ensaio", ["customer"]);
for (const [kind, partnerId, price] of [["purchase", producer, 11_000], ["sale", customer, 12_500], ["sale", customer, 12_700]]) await soft(`${kind} contract`, () => must(DonoUm, one, "POST", "/contracts", { kind, partner_id: partnerId, product_id: soy, harvest_id: harvest, quantity: 30_000_000, pricing: "fixed", price_per_sack: price, payment_modality: "term", payment_term_days: 30, delivery_from: plus(1), delivery_until: plus(40) }));

const metric = (title, formula) => ({ id: randomUUID(), kind: "number", title, width: 1, format: "auto", formula });
const cards = [
  metric("Saldo ensaio", { metric: "finance.account_balance" }),
  metric("A pagar ensaio", { metric: "finance.payable_open" }),
  metric("A receber ensaio", { metric: "finance.receivable_open" }),
  metric("Sobra ensaio", { op: "sub", args: [{ metric: "finance.receivable_open" }, { metric: "finance.payable_open" }] }),
];
const putCards = async (person, list) => must(person, one, "PUT", "/dashboard", { version: (await must(person, one, "GET", "/dashboard")).version, cards: list });
await putCards(DonoUm, cards);
await putCards(Restrito, [metric("Meu saldo", { metric: "finance.account_balance" })]);
await putCards(Desligado, [metric("Saldo do desligado", { metric: "finance.account_balance" })]);
await sleep(75_000);
await api.stop();

console.log("== The day of the upgrade, still on the production version");
setClock(`${today} 15:00:00`);
api = await startApi(OLD_APP, "scvc");
const list = await must(DonoUm, one, "GET", "/members?per_page=100");
const back = list.find((entry) => entry.user_id === Readicionado.id || entry.user?.id === Readicionado.id);
await must(DonoUm, one, "DELETE", `/members/${back.id}`);
await member(one, DonoUm, Readicionado, "restricted", ["account:read"]);
await sleep(80_000);

const readers = [[DonoUm, one, "owner1"], [Autorizado, one, "all-read"], [Restrito, one, "one-permission"], [SemPermissao, one, "no-permission"], [Desligado, one, "terminated"], [DonoDois, two, "owner2"]];
for (const path of paths.keys()) paths[path] = paths[path].replaceAll("{harvest}", harvest).replaceAll("{from}", plus(-60)).replaceAll("{to}", plus(60)).replaceAll("competence={month}", `competence=${today.slice(0, 7)}-01`).replaceAll("{month}", today.slice(0, 7)).replaceAll("{year}", today.slice(0, 4));
const answersBefore = await readAll(readers);
const statuses = {};
for (const { status } of Object.values(answersBefore)) statuses[status] = (statuses[status] ?? 0) + 1;
report.facts.answersRead = { total: Object.keys(answersBefore).length, statuses };
console.log("answers", JSON.stringify(report.facts.answersRead));
report.facts.notOkForOwner = Object.entries(answersBefore).filter(([key, value]) => key.startsWith("owner1") && value.status !== 200).map(([key, value]) => `${key} ${value.status} ${value.json?.error?.code ?? ""}`);
console.log(report.facts.notOkForOwner.join("\n"));
const access = async (person, companyId = one) => (await must(person, null, "GET", "/companies?per_page=100")).some((entry) => entry.id === companyId);
const accessAll = async () => ({ desligado: await access(Desligado), desligadoOutraEmpresa: await access(Desligado, two), readicionado: await access(Readicionado), saiHoje: await access(SaiHoje), recontratado: await access(Recontratado), socioDono: await access(Socio), ativo: await access(Ativo) });
const accessBefore = await accessAll();
check("Before: every terminated employee still has the access", Object.values(accessBefore).every(Boolean), JSON.stringify(accessBefore));

const foreseen = rows("scvc", readFileSync("ended-access.sql", "utf8"));
check("The query for the publish guide lists who loses the access", foreseen.length === 1 && foreseen[0][1] === "Pessoa Desligado", JSON.stringify(foreseen));

const decided = rows("scvc", readFileSync("ended-access-full.sql", "utf8"));
const loses = decided.filter((row) => row[0] === "PERDE").map((row) => `${row[1]}|${row[3]}`);
check("The reviewed query lists the same people", JSON.stringify(loses) === JSON.stringify(foreseen.map((row) => `${row[0]}|${row[1]}`)), decided.map((row) => row.join(" / ")).join("; "));

const browser = await chromium.launch();
const values = (await must(DonoUm, one, "GET", "/dashboard/values"));
const balance = (await must(DonoUm, one, "GET", "/accounts?per_page=100")).reduce((total, account) => total + (account.balance ?? 0), 0);
console.log("values", JSON.stringify(values).slice(0, 900), "balance", balance);
const expected = [...cards.map((card) => card.title), money(balance)];
let stopWeb = await startWeb(OLD_WEB);
const oldScreen = await screen(browser, DonoUm, one, "/painel", expected);
check("Old web, old API: the owner's cards on the screen", oldScreen.missing.length === 0, oldScreen.missing.length ? `missing ${oldScreen.missing}; ${oldScreen.shown.slice(0, 500)}` : oldScreen.shown.slice(0, 400));
await stopWeb();
report.facts.oldStopMs = await api.stop();

const shape = columnsOf("scvc");
const tablesBefore = listTables("scvc");
const before = snapshot("scvc", shape);
const rowCount = Object.values(before).reduce((total, entry) => total + Number(entry.split(":")[0]), 0);
report.facts.data = { tables: tablesBefore.length, filled: Object.values(before).filter((entry) => !entry.startsWith("0:")).length, rows: rowCount };
let begun = performance.now();
docker(["pg_dump", "-U", "postgres", "-Fc", "-f", "/tmp/before.dump", "scvc"]);
report.facts.dumpMs = Math.round(performance.now() - begun);

console.log("== The new version over the same database");
api = await startApi(NEW_APP, "scvc");
const upAt = api.startedAt;
check("The new version starts on the database of production", api.up, api.up ? `healthy after ${api.ms} ms` : api.log.slice(-1500));
const right = snapshot("scvc", shape);
const migrationTables = tablesBefore.filter((name) => name.endsWith("_sqlx_migrations"));
const applied = migrationTables.flatMap((name) => rows("scvc", `SELECT '${name}', version, description, success, round(execution_time / 1e6, 2) FROM ${name.split(".").map((part) => `"${part}"`).join(".")} WHERE installed_on >= '${today} 15:00:00+00' ORDER BY version`));
report.facts.migrations = applied;
check("Migrations applied", applied.length === 3 && applied.every((row) => row[3] === "t"), applied.map((row) => `${row[0]} ${row[1]} ${row[2]} ${row[4]} ms`).join("; "));
const moved = changed(before, right).filter((name) => !migrationTables.includes(name));
check("Every table that existed, right after the migrations", moved.length === 0, `${tablesBefore.length} tables, ${rowCount} rows, different: ${moved.join(", ") || "none"}; snapshot ${Math.round((performance.now() - upAt) / 1000)} s after the start`);
const added = listTables("scvc").filter((name) => !tablesBefore.includes(name));
report.facts.newTables = added;
const newColumns = Object.entries(columnsOf("scvc")).flatMap(([table, columns]) => (shape[table] ? columns.filter((one) => !shape[table].includes(one)).map((one) => `${table}.${one}`) : []));
check("What the migrations add", true, `tables ${added.join(", ")}; columns ${newColumns.join(", ")}`);
const answersAfter = await readAll(readers);
const readSeconds = Math.round((performance.now() - upAt) / 1000);
const answerDiffs = compareAnswers(answersBefore, answersAfter);
writeFileSync(`${OUT}/answers-diff.txt`, answerDiffs.join("\n"));
check("Every figure and list the API answers, before and after", answerDiffs.length === 0, `${Object.keys(answersBefore).length} answers, ended ${readSeconds} s after the start; ${answerDiffs.length} differences: ${answerDiffs.slice(0, 12).join("; ")}`);
const kept = await must(DonoUm, one, "GET", "/dashboard");
check("The dashboard keeps its cards", differences(cards, kept.cards).length === 0, `${kept.cards.length} cards, version ${kept.version}`);
check("The session opened before still works", (await call(DonoUm, null, "GET", "/me")).status === 200);
const again = await logInAgain(DonoUm);
const againTwo = await logInAgain(SemPermissao);
check("A new login by code works", (await call(again, one, "GET", "/accounts")).status === 200 && (await call(againTwo, null, "GET", "/me")).status === 200);

console.log("== The terminated employees");
let endedAt = null;
while (performance.now() - upAt < 150_000) {
  if (!(await access(Desligado))) { endedAt = Math.round((performance.now() - upAt) / 1000); break; }
  await sleep(1_000);
}
await sleep(15_000);
const accessAfter = await accessAll();
const wanted = { desligado: false, desligadoOutraEmpresa: true, readicionado: true, saiHoje: true, recontratado: true, socioDono: true, ativo: true };
check("The start job ends only the due access", JSON.stringify(accessAfter) === JSON.stringify(wanted), `ended ${endedAt} s after the start; ${JSON.stringify(accessAfter)}`);
const marks = () => rows("scvc", `SELECT id, terminated_on, termination_published_at IS NOT NULL FROM staff.employees WHERE terminated_on IS NOT NULL ORDER BY terminated_on, id`).map(([id, on, done]) => `${Object.entries(employees).find(([, value]) => value === id)?.[0]} ${on} published=${done}`);
check("Terminations marked", true, marks().join("; "));
const denied = await call(Desligado, one, "GET", "/accounts");
check("The ended access answers", denied.status === 403, `${denied.status} ${JSON.stringify(denied.json).slice(0, 200)}`);
const left = rows("scvc", `SELECT count(*) FROM dashboard.dashboards WHERE user_id = '${Desligado.id}'`);
check("The dashboard of who lost the access", true, `rows left: ${left}`);
const afterJobs = snapshot("scvc", shape);
report.facts.changedByJobs = changed(right, afterJobs);
check("Tables written after the start (jobs, logins, records)", true, report.facts.changedByJobs.join(", "));
const answersJobs = await readAll(readers.filter(([, , tag]) => tag !== "terminated"));
const jobDiffs = compareAnswers(Object.fromEntries(Object.entries(answersBefore).filter(([key]) => !key.startsWith("terminated"))), answersJobs);
writeFileSync(`${OUT}/answers-diff-after-jobs.txt`, jobDiffs.join("\n"));
const figureDiffs = jobDiffs.filter((line) => !/^\S+ \/(members|member-names|tasks\/people)/.test(line));
check("The same answers after the start's jobs, but for members and employees", figureDiffs.length === 0, `${jobDiffs.length} differences, ${figureDiffs.length} of them elsewhere: ${jobDiffs.slice(0, 8).join("; ")}`);

stopWeb = await startWeb(NEW_WEB);
const newScreen = await screen(browser, DonoUm, one, "/painel", expected);
const sameVersion = (await must(DonoUm, one, "GET", "/dashboard")).version === kept.version;
check("New web, new API: the same cards and balance, nothing written", newScreen.missing.length === 0 && sameVersion, newScreen.missing.length ? `missing ${newScreen.missing}; ${newScreen.shown.slice(0, 500)}` : newScreen.shown.slice(0, 400));
const emptyBefore = (await must(Autorizado, one, "GET", "/dashboard")).cards.length;
const filled = await screen(browser, Autorizado, one, "/painel", []);
const emptyAfter = (await must(Autorizado, one, "GET", "/dashboard")).cards.length;
check("New web: who had no cards gets the suggested ones", emptyBefore === 0 && emptyAfter > 0, `${emptyBefore} -> ${emptyAfter} cards; ${filled.shown.slice(0, 200)}`);
await stopWeb();
report.facts.newStopMs = await api.stop();

console.log("== The way back");
const refused = await startApi(OLD_APP, "scvc");
if (refused.up) await refused.stop();
check("The old API refuses to start on the upgraded database", !refused.up, refused.up ? "it started" : `exit ${refused.code}: ${refused.log.split("\n").filter((line) => line.includes("ERROR")).join(" ").slice(0, 400)}`);
sql("postgres", "CREATE DATABASE scvc_back");
begun = performance.now();
docker(["pg_restore", "-U", "postgres", "-d", "scvc_back", "--exit-on-error", "/tmp/before.dump"]);
report.facts.restoreMs = Math.round(performance.now() - begun);
const restored = snapshot("scvc_back", shape);
check("The restored copy equals the data from before", changed(before, restored).length === 0, `restored in ${report.facts.restoreMs} ms; different: ${changed(before, restored).join(", ") || "none"}`);
api = await startApi(OLD_APP, "scvc_back");
check("The old API starts on the restored copy", api.up, api.up ? `healthy after ${api.ms} ms` : api.log.slice(-800));
const answersBack = await readAll(readers);
const backDiffs = compareAnswers(answersBefore, answersBack);
writeFileSync(`${OUT}/answers-diff-back.txt`, backDiffs.join("\n"));
check("After the return, the same answers", backDiffs.length === 0, `${backDiffs.length} differences: ${backDiffs.slice(0, 8).join("; ")}`);
check("After the return, the ended access is back", await access(Desligado));
await sleep(61_000);
check("After the return, a login by code works", (await call(await logInAgain(Autorizado), one, "GET", "/accounts")).status === 200);
await api.stop();

console.log("== The night after the upgrade: the daily run at 00:05 of Brasília");
setClock(`${plus(1)} 02:57:30`);
api = await startApi(NEW_APP, "scvc");
await sleep(150_000);
check("Before midnight, who leaves today keeps the access", await access(SaiHoje), new Date().toISOString());
let nightAt = null;
while (performance.now() - api.startedAt < 600_000) {
  if (!(await access(SaiHoje))) { nightAt = new Date().toISOString(); break; }
  await sleep(2_000);
}
check("The daily run ends the access of who left yesterday", nightAt !== null, `ended at ${nightAt}; ${JSON.stringify(await accessAll())}; ${marks().join("; ")}`);
await api.stop();
await browser.close();

report.facts.payrollTitle = Boolean(payroll);
console.log(JSON.stringify(report.facts, null, 1));
writeFileSync(`${OUT}/report.json`, JSON.stringify(report, null, 1));
if (!existsSync(LOG)) failed += 1;
console.log(`failed checks: ${failed}`);
process.exit(failed ? 1 : 0);
