import { describe, expect, it } from "vitest";

import { formatDateTime } from "@/lib/formatters";

import { removalLine } from "./removal";

const AT = "2026-12-29T13:00:00Z";
const when = formatDateTime(AT);

describe("removalLine", () => {
  it.each([
    [{ reason: "Pesagem repetida", user_id: "u1", user_name: "Ana Souza" }, `Removido por Ana Souza em ${when}. Motivo: Pesagem repetida`],
    [{ reason: "Pesagem repetida", user_id: "u1", user_name: null }, `Removido por um ex-membro em ${when}. Motivo: Pesagem repetida`],
    [{ reason: null, user_id: null, user_name: null }, `Removido em ${when}. Sem motivo registrado.`],
  ])("says who, when and why (%#)", (removal, line) => {
    expect(removalLine({ deleted_at: AT, removal })).toBe(line);
  });

  it("says nothing of a ticket that was not removed", () => {
    expect(removalLine({ deleted_at: null })).toBeNull();
  });
});
