import type { UseQueryResult } from "@tanstack/react-query";

export const CHIP_NAME_LOADING = "…";
export const CHIP_NAME_UNKNOWN = "não encontrado";
export const CHIP_NAME_HIDDEN = "selecionado";

type NamedQuery = Pick<UseQueryResult<{ name: string }>, "data" | "isPending">;

// Never the raw id: loading shows "…", a settled lookup without data says it was not found,
// and a member who cannot read the record sees a neutral word.
export function chipNameOf(
  id: string | null,
  canRead: boolean,
  missing: boolean,
  query: NamedQuery,
): string | null {
  if (id === null) return null;
  if (!canRead) return CHIP_NAME_HIDDEN;
  if (missing) return CHIP_NAME_UNKNOWN;
  if (query.data) return query.data.name;
  return query.isPending ? CHIP_NAME_LOADING : CHIP_NAME_UNKNOWN;
}
