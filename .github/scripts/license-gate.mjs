import { appendFileSync, readFileSync } from "node:fs";

const [mode, file] = process.argv.slice(2);

const STRONG = [/\bAGPL/i, /(^|[^A-Z])GPL/i, /\bSSPL/i];
const WEAK = [/\bLGPL/i, /\bMPL/i];
const UNKNOWN = /^$|unknown|unlicensed|see license in/i;

const matches = (patterns, text) => patterns.some((p) => p.test(text));

const alternatives = (expression) =>
  expression
    .replace(/[()]/g, " ")
    .split(/\s+OR\s+/i)
    .map((s) => s.trim())
    .filter(Boolean);

const classify = (expression) => {
  if (UNKNOWN.test(expression.trim())) return "unknown";
  const kinds = alternatives(expression).map((alt) =>
    matches(WEAK, alt) && !matches(STRONG, alt.replace(/\bLGPL/gi, "")) ? "weak" : matches(STRONG, alt) ? "strong" : "permissive",
  );
  if (kinds.includes("permissive")) return "permissive";
  if (kinds.includes("weak")) return "weak";
  return "strong";
};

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
if (!readers[mode] || !file) {
  console.error("Usage: license-gate.mjs <pnpm|cargo> <licenses.json>");
  process.exit(2);
}

const packages = readers[mode](JSON.parse(readFileSync(file, "utf8")));
const byKind = (kind) => packages.filter((p) => classify(p.license) === kind);
const strong = byKind("strong");
const weak = byKind("weak");
const unknown = byKind("unknown");

const line = (p) => `- ${p.name} ${p.version}: ${p.license || "(none)"}`;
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
