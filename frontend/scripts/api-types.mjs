import { readFileSync, writeFileSync } from "node:fs";

import openapiTS, { astToString, COMMENT_HEADER } from "openapi-typescript";

const SOURCE = process.argv[2] ?? new URL("../../backend/openapi.json", import.meta.url);
const TARGET = process.argv[3] ?? new URL("../src/lib/api/schema.ts", import.meta.url);

const ast = await openapiTS(JSON.parse(readFileSync(SOURCE, "utf8")), { silent: true });
writeFileSync(TARGET, `${COMMENT_HEADER}${astToString(ast)}`, "utf8");
