import { readFileSync, writeFileSync } from "node:fs";

import openapiTS, { astToString, COMMENT_HEADER } from "openapi-typescript";

const SOURCE = process.argv[2] ?? new URL("../../backend/openapi.json", import.meta.url);
const TARGET = process.argv[3] ?? new URL("../src/lib/api/schema.ts", import.meta.url);
const METHODS = ["get", "put", "post", "delete", "options", "head", "patch", "trace"];

const spec = JSON.parse(readFileSync(SOURCE, "utf8"));

const operations = Object.values(spec.paths ?? {}).flatMap((item) =>
  METHODS.map((method) => item[method]).filter(Boolean),
);

const uses = new Map();
for (const operation of operations) {
  if (operation.operationId) {
    uses.set(operation.operationId, (uses.get(operation.operationId) ?? 0) + 1);
  }
}

const repeated = [...uses].filter(([, count]) => count > 1).map(([id]) => id);
for (const operation of operations) {
  if (repeated.includes(operation.operationId)) delete operation.operationId;
}
if (repeated.length > 0) {
  console.warn(
    `openapi.json repeats the operationId of ${repeated.join(", ")}; those operations are typed inline under paths.`,
  );
}

const ast = await openapiTS(spec, { silent: true });
writeFileSync(TARGET, `${COMMENT_HEADER}${astToString(ast)}`, "utf8");
