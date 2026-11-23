import { appendFileSync, readFileSync } from "node:fs";
import { classify, sanitize } from "./license-classify.mjs";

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

main();
