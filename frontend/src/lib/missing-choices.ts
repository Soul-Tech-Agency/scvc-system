import type { Query } from "@tanstack/react-query";

import { isApiError } from "@/lib/api/api-error";
import { recordIdOf, type RememberedValues } from "@/lib/remembered-screens";

const LISTED_BY: Readonly<Record<string, readonly string[]>> = {
  area: ["tasks", "areas"],
  balanca: ["weighing", "scales"],
  conta: ["finance", "accounts"],
  imposto: ["finance", "withholding-taxes"],
  perfil: ["tax-profiles"],
  propriedade: ["properties"],
  setor: ["tasks", "sectors"],
};

const WHOLE_LIST_PARAMS: ReadonlySet<string> = new Set(["page", "per_page", "include_removed"]);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function wholeListIds(query: Query): ReadonlySet<unknown> | null {
  const narrowed = query.queryKey.some(
    (part) => isRecord(part) && Object.keys(part).some((name) => part[name] !== undefined && !WHOLE_LIST_PARAMS.has(name)),
  );
  const body: unknown = query.state.data;
  if (narrowed || query.state.status !== "success" || !isRecord(body)) return null;
  const { data, meta } = body;
  if (!Array.isArray(data) || !isRecord(meta) || typeof meta.total !== "number" || meta.total > data.length) return null;
  return new Set(data.map((record: unknown) => (isRecord(record) ? record.id : undefined)));
}

export function missingChoices(values: RememberedValues, queries: readonly Query[]): string[] {
  return Object.entries(values)
    .filter(([name, value]) => {
      const id = recordIdOf(value);
      if (id === null) return false;
      const root = Object.hasOwn(LISTED_BY, name) ? LISTED_BY[name] : null;
      return queries.some((query) => {
        if (query.queryKey.includes(id)) return isApiError(query.state.error) && query.state.error.status === 404;
        if (!root?.every((part, index) => query.queryKey[index] === part)) return false;
        const ids = wholeListIds(query);
        return ids !== null && !ids.has(id);
      });
    })
    .map(([name]) => name);
}
