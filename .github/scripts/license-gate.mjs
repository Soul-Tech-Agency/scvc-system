import { appendFileSync, existsSync, lstatSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { cargoLicense, classifyAllowed, denyAllowList, packageLicense, sanitize } from "./license-classify.mjs";

const packageDirs = (modules) =>
  readdirSync(modules).flatMap((entry) => {
    const path = join(modules, entry);
    if (entry.startsWith(".") || lstatSync(path).isSymbolicLink()) return [];
    if (entry.startsWith("@")) {
      return readdirSync(path)
        .map((scoped) => join(path, scoped))
        .filter((scopedPath) => !lstatSync(scopedPath).isSymbolicLink());
    }
    return [path];
  });

const fromPnpmStore = (nodeModules) => {
  const store = join(nodeModules, ".pnpm");
  if (!existsSync(store)) throw new Error(`${store} not found: install the dependencies with pnpm first`);
  const found = new Map();
  for (const entry of readdirSync(store)) {
    const modules = join(store, entry, "node_modules");
    if (!existsSync(modules)) continue;
    for (const dir of packageDirs(modules)) {
      const manifest = join(dir, "package.json");
      if (!existsSync(manifest)) continue;
      const pkg = JSON.parse(readFileSync(manifest, "utf8"));
      const license = packageLicense(pkg);
      const key = `${pkg.name}\u0000${license}`;
      const item = found.get(key) ?? { name: pkg.name, versions: new Set(), license };
      item.versions.add(String(pkg.version ?? ""));
      found.set(key, item);
    }
  }
  return [...found.values()]
    .map((item) => ({ name: item.name, version: [...item.versions].sort().join(", "), license: item.license }))
    .sort((a, b) => String(a.name).localeCompare(String(b.name)));
};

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
    console.error("Usage: license-gate.mjs cargo <cargo-metadata.json> <deny.toml> [label] | license-gate.mjs pnpm <node_modules> <deny.toml> [label]");
    process.exit(2);
  }
  const allowed = denyAllowList(readFileSync(denyToml, "utf8"));
  const name = label ? ` (${sanitize(label)})` : "";
  const failures =
    mode === "cargo"
      ? check(`Rust dependency licenses${name}`, fromCargo(JSON.parse(readFileSync(file, "utf8"))), allowed, false)
      : check(`Node dependency licenses${name}`, fromPnpmStore(file), allowed, true);
  if (failures.length) {
    console.error(`License gate failed: ${failures.join(" ")}`);
    process.exit(1);
  }
};

main();
