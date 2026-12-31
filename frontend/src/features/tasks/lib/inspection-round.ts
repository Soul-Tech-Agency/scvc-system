import { createSerializer, parseAsString, parseAsStringLiteral } from "nuqs";

export const ROUND_VIEWS = ["faltam", "todos"] as const;

export type RoundView = (typeof ROUND_VIEWS)[number];

export const roundParams = { setor: parseAsString, ver: parseAsStringLiteral(ROUND_VIEWS) };

export const roundUrl = createSerializer(roundParams);
