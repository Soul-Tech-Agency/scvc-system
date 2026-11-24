import { appendFileSync, readFileSync } from "node:fs";
import { classify, classifyAllowed, denyAllowList, sanitize } from "./license-classify.mjs";

const FRONTEND_EXTRA_ALLOWED = ["0BSD"];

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

const line = (p) => `- ${sanitize(p.name)} ${sanitize(p.version)}: ${sanitize(p.license) || "(none)"}`;
const section = (title, list) => (list.length ? [`### ${title}`, "", ...list.map(line), ""] : []);

const report = (title, sections, clean) => {
  const body = sections.flatMap(([heading, list]) => section(heading, list));
  const summary = [`## ${title}`, "", ...body, body.length ? "" : clean].join("\n");
  console.log(summary);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${summary}\n`);
  }
};

const WEAK_HEADING = "Weak copyleft: LGPL, MPL (report only; each new one needs the user's approval)";

const checkCargo = (packages) => {
  const byKind = (kind) => packages.filter((p) => classify(p.license) === kind);
  const strong = byKind("strong");
  report(
    "Rust dependency licenses",
    [
      ["Strong copyleft: AGPL, GPL, SSPL (fails)", strong],
      [WEAK_HEADING, byKind("weak")],
      ["Unknown license (report only; cargo deny decides)", byKind("unknown")],
    ],
    "No copyleft or unknown licenses found.",
  );
  return strong.length ? `${strong.length} dependencies only available under AGPL, GPL, or SSPL.` : null;
};

const checkPnpm = (packages, denyToml) => {
  const allowed = [...denyAllowList(readFileSync(denyToml, "utf8")), ...FRONTEND_EXTRA_ALLOWED];
  const byKind = (kinds) => packages.filter((p) => kinds.includes(classifyAllowed(p.license, allowed)));
  const failing = byKind(["strong", "denied"]);
  report(
    "Frontend dependency licenses",
    [
      [`Not in the allow-list (fails until the user approves it). Allowed: ${allowed.join(", ")}`, failing],
      [WEAK_HEADING, byKind(["weak"])],
    ],
    "Every license is in the allow-list; no copyleft found.",
  );
  return failing.length ? `${failing.length} dependencies under a license outside the allow-list.` : null;
};

const main = () => {
  const [mode, file, denyToml] = process.argv.slice(2);
  if (!file || !(mode === "cargo" || (mode === "pnpm" && denyToml))) {
    console.error("Usage: license-gate.mjs cargo <cargo-metadata.json> | license-gate.mjs pnpm <licenses.json> <deny.toml>");
    process.exit(2);
  }
  const data = JSON.parse(readFileSync(file, "utf8"));
  const failure = mode === "cargo" ? checkCargo(fromCargo(data)) : checkPnpm(fromPnpm(data), denyToml);
  if (failure) {
    console.error(`License gate failed: ${failure}`);
    process.exit(1);
  }
};

main();
