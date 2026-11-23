import { appendFileSync, readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const STRONG = [/\bAGPL/i, /(^|[^A-Z])GPL/i, /\bSSPL/i];
const WEAK = [/\bLGPL/i, /\bMPL/i];
const UNKNOWN = /^$|unknown|unlicensed|see license in/i;
const RANK = { permissive: 0, weak: 1, strong: 2 };

const classifyId = (id) => {
  if (STRONG.some((p) => p.test(id.replace(/\bLGPL/gi, "")))) return "strong";
  if (WEAK.some((p) => p.test(id))) return "weak";
  return "permissive";
};

const tokenize = (expression) => expression.match(/\(|\)|[^\s()]+/g) ?? [];

const parse = (expression) => {
  const tokens = tokenize(expression);
  let i = 0;
  const peek = () => tokens[i]?.toUpperCase();
  const fail = () => {
    throw new Error(`Invalid license expression: ${expression}`);
  };
  const atom = () => {
    const token = tokens[i++];
    if (token === undefined || token === ")") fail();
    if (token === "(") {
      const kind = or();
      if (tokens[i++] !== ")") fail();
      return kind;
    }
    if (["AND", "OR", "WITH"].includes(token.toUpperCase())) fail();
    const kind = classifyId(token);
    if (peek() === "WITH") {
      i += 1;
      if (tokens[i++] === undefined) fail();
    }
    return kind;
  };
  const and = () => {
    let kind = atom();
    while (peek() === "AND") {
      i += 1;
      const right = atom();
      if (RANK[right] > RANK[kind]) kind = right;
    }
    return kind;
  };
  const or = () => {
    let kind = and();
    while (peek() === "OR") {
      i += 1;
      const right = and();
      if (RANK[right] < RANK[kind]) kind = right;
    }
    return kind;
  };
  const kind = or();
  if (i !== tokens.length) fail();
  return kind;
};

export const classify = (expression) => {
  if (UNKNOWN.test(expression.trim())) return "unknown";
  try {
    return parse(expression);
  } catch {
    return tokenize(expression).some((token) => classifyId(token) === "strong") ? "strong" : "unknown";
  }
};

export const sanitize = (value) => String(value ?? "").replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]+/g, " ").trim();

const fromPnpm = (data) =>
  Object.entries(data).flatMap(([license, packages]) =>
    packages.map((pkg) => ({
      name: pkg.name,
      version: Array.isArray(pkg.versions) ? pkg.versions.join(", ") : (pkg.version ?? ""),
      license,
    })),
  );

const fromCargo = (metadata) =>
  metadata.packages
    .filter((pkg) => pkg.source !== null)
    .map((pkg) => ({ name: pkg.name, version: pkg.version, license: pkg.license ?? "" }));

const readers = { pnpm: fromPnpm, cargo: fromCargo };

const main = () => {
  const [mode, file] = process.argv.slice(2);
  if (!readers[mode] || !file) {
    console.error("Usage: license-gate.mjs <pnpm|cargo> <licenses.json>");
    process.exit(2);
  }

  const packages = readers[mode](JSON.parse(readFileSync(file, "utf8")));
  const byKind = (kind) => packages.filter((p) => classify(p.license) === kind);
  const strong = byKind("strong");
  const weak = byKind("weak");
  const unknown = byKind("unknown");

  const line = (p) => `- ${sanitize(p.name)} ${sanitize(p.version)}: ${sanitize(p.license) || "(none)"}`;
  const section = (title, list) => (list.length ? [`### ${title}`, "", ...list.map(line), ""] : []);
  const title = mode === "cargo" ? "Rust dependency licenses" : "Frontend dependency licenses";

  const summary = [
    `## ${title}`,
    "",
    ...section("Strong copyleft: AGPL, GPL, SSPL (fails)", strong),
    ...section("Weak copyleft: LGPL, MPL (report only; each new one needs the user's approval)", weak),
    ...section("Unknown license (report only; review by hand)", unknown),
    strong.length || weak.length || unknown.length ? "" : "No copyleft or unknown licenses found.",
  ].join("\n");

  console.log(summary);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${summary}\n`);
  }

  if (strong.length) {
    console.error(`License gate failed: ${strong.length} dependencies only available under AGPL, GPL, or SSPL.`);
    process.exit(1);
  }
};

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
