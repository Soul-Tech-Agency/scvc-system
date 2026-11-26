import { appendFileSync, readFileSync } from "node:fs";
import { cargoLicense, classifyAllowed, denyAllowList, sanitize } from "./license-classify.mjs";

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
    .map((pkg) => ({ name: pkg.name, version: pkg.version, license: cargoLicense(pkg.license) }));

const describe = (p) => `${sanitize(p.name)} ${sanitize(p.version)}: ${sanitize(p.license) || "(none)"}`;
const line = (p) => `- ${describe(p)}`;
const section = (title, list) => (list.length ? [`### ${title}`, "", ...list.map(line), ""] : []);
const escapeData = (value) => value.replace(/%/g, "%25").replace(/\r/g, "%0D").replace(/\n/g, "%0A");

const report = (title, sections, clean) => {
  const body = sections.flatMap(([heading, list]) => section(heading, list));
  const summary = [`## ${title}`, "", ...body, body.length ? "" : clean].join("\n");
  console.log(summary);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${summary}\n`);
  }
};

const STRONG_HEADING = "Strong copyleft: AGPL, GPL, SSPL (fails)";
const WEAK_HEADING = "Weak copyleft: LGPL, MPL (warning only; each new one needs the user's approval)";

const check = (title, packages, allowed, outsideFails) => {
  const byKind = (kind) => packages.filter((p) => classifyAllowed(p.license, allowed) === kind);
  const strong = byKind("strong");
  const outside = byKind("denied");
  const weak = byKind("weak");
  const outsideHeading = outsideFails
    ? `Not in the allow-list (fails until the user approves it). Allowed: ${allowed.join(", ")}`
    : "Not in the allow-list by its declared license (report only; cargo deny decides, with the clarifications and exceptions of deny.toml)";
  report(
    title,
    [
      [STRONG_HEADING, strong],
      [outsideHeading, outside],
      [WEAK_HEADING, weak],
    ],
    "Every license is in the allow-list; no copyleft found.",
  );
  for (const p of weak) {
    console.log(`::warning title=Weak copyleft license (LGPL or MPL)::${escapeData(describe(p))}`);
  }
  const failures = [];
  if (strong.length) failures.push(`${strong.length} dependencies only available under AGPL, GPL, or SSPL.`);
  if (outsideFails && outside.length) failures.push(`${outside.length} dependencies under a license outside the allow-list.`);
  return failures;
};

const main = () => {
  const [mode, file, denyToml, label] = process.argv.slice(2);
  if (!(mode === "cargo" || mode === "pnpm") || !file || !denyToml) {
    console.error("Usage: license-gate.mjs cargo|pnpm <cargo-metadata.json|licenses.json> <deny.toml> [label]");
    process.exit(2);
  }
  const allowed = denyAllowList(readFileSync(denyToml, "utf8"));
  const data = JSON.parse(readFileSync(file, "utf8"));
  const name = label ? ` (${sanitize(label)})` : "";
  const failures =
    mode === "cargo"
      ? check(`Rust dependency licenses${name}`, fromCargo(data), allowed, false)
      : check(`Node dependency licenses${name}`, fromPnpm(data), allowed, true);
  if (failures.length) {
    console.error(`License gate failed: ${failures.join(" ")}`);
    process.exit(1);
  }
};

main();
