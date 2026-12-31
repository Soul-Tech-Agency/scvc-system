import { readFileSync } from "node:fs";
import { join } from "node:path";

import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { blockAfter, contrastRatio, parseTokens } from "@/test/color";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";

import {
  aChangeRecord,
  renderPage,
  serveChangeRecord,
  serveChangeRecords,
  serveMe,
} from "../test/helpers";
import { ChangeRecordPage } from "./change-record-page";
import { ChangeRecordsPage } from "./change-records-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const RESTRICTED_TITLE = "Você não tem permissão para ver este dado.";
const ANONYMIZED_TITLE = "Dado pessoal anonimizado porque a pessoa foi apagada do sistema.";

async function rowsOf(name: string) {
  const table = await screen.findByRole("table", { name });
  return within(table).getAllByRole("row").slice(1);
}

describe("ChangeRecordPage with restricted values", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
  });

  it("shows a register with restricted values as the saved data with the lock", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "party.partner.register",
        before: null,
        after: { name: "Conta Bradesco", pix_key: "[restricted]", holder: { document: "[restricted]" } },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const table = await screen.findByRole("table", { name: "Dados cadastrados" });
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual(["Campo", "Valor"]);
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows.map((row) => row.textContent)).toEqual([
      "NomeConta Bradesco",
      "Chave PIXDado restrito",
      "Titular · DocumentoDado restrito",
    ]);
    expect(within(rows[1]).getByText("Dado restrito")).toHaveAttribute("title", RESTRICTED_TITLE);
    expect(table).not.toHaveTextContent("[restricted]");
    expect(screen.getByRole("region", { name: "Quem e quando" })).toHaveTextContent("RegistroParceiro · Conta Bradesco");
  });

  it("says, even to the owner, that the ids of the other line of a transfer are the other company's", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "inventory.movement.register",
        before: null,
        after: { lines: [{ owner_id: "o1" }, { owner_id: "[restricted]" }], notes: "[restricted]" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await rowsOf("Dados cadastrados");
    expect(rows).toHaveLength(3);
    expect(within(rows[0]).queryByText("Dado restrito")).toBeNull();
    expect(within(rows[1]).getByText("Dado restrito")).toHaveAttribute("title", "Este dado é da outra companhia.");
    expect(within(rows[2]).getByText("Dado restrito")).toHaveAttribute("title", RESTRICTED_TITLE);
  });

  it("shows a purge with restricted values as the last data", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "party.partner.purge",
        before: { name: "[restricted]", pix_key: "[restricted]", types: ["producer"] },
        after: null,
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await rowsOf("Dados apagados");
    expect(rows.map((row) => row.textContent)).toEqual([
      "NomeDado restrito",
      "Chave PIXDado restrito",
      "TiposProdutor",
    ]);
    expect(screen.getByRole("region", { name: "Quem e quando" })).toHaveTextContent("RegistroParceiro · Dado restrito");
  });

  it("lists a field restricted on one side only among the changed ones", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { name: "Conta", pix_key: "chave-antiga", bank: "001" },
        after: { name: "Conta", pix_key: "[restricted]", bank: "001" },
      }),
    );
    const { unmount } = renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await rowsOf("O que mudou");
    expect(rows.map((row) => row.textContent)).toEqual(["Chave PIXchave-antigaDado restrito"]);
    unmount();

    serveChangeRecord(
      aChangeRecord({
        before: { name: "Conta", pix_key: "[restricted]" },
        after: { name: "Conta" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const reverse = await rowsOf("O que mudou");
    expect(reverse.map((row) => row.textContent)).toEqual(["Chave PIXDado restrito—não informado"]);
  });

  it("keeps the restricted rows out of the muted style when the unchanged ones are shown", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { name: "Conta", pix_key: "[restricted]", bank: "001" },
        after: { name: "Conta", pix_key: "[restricted]", bank: "001" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const changedOnly = await rowsOf("O que mudou");
    expect(changedOnly).toHaveLength(1);
    expect(changedOnly[0]).toHaveTextContent("Chave PIXDado restritoDado restrito");
    expect(screen.queryByText("Nenhum campo mudou.")).toBeNull();

    await userEvent.click(screen.getByRole("checkbox", { name: "Mostrar o que não mudou" }));

    const all = await rowsOf("O que mudou");
    expect(all).toHaveLength(3);
    expect(all[0]).toHaveTextContent("Nome");
    expect(all[0]).toHaveClass("text-muted-foreground");
    expect(all[1]).toHaveTextContent("Chave PIX");
    expect(all[1]).not.toHaveClass("text-muted-foreground");
    expect(all[2]).toHaveTextContent("Dados bancários");
    expect(all[2]).toHaveClass("text-muted-foreground");
    expect(screen.getByText("3 campos mostrados")).toBeInTheDocument();
  });

  it("shows a restricted value in every kind of field as the lock text, never formatted", async () => {
    const restricted = {
      phone: "[restricted]",
      document: "[restricted]",
      cost: "[restricted]",
      price: "[restricted]",
      zip: "[restricted]",
      role: "[restricted]",
      types: ["[restricted]"],
      active: "[restricted]",
    };
    serveChangeRecord(aChangeRecord({ before: restricted, after: restricted }));
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await rowsOf("O que mudou");
    expect(rows).toHaveLength(8);
    rows.forEach((row) => expect(row).toHaveTextContent(/Dado restritoDado restrito$/));
    const table = screen.getByRole("table", { name: "O que mudou" });
    expect(table).not.toHaveTextContent("[restricted]");
    expect(table).not.toHaveTextContent("R$");
    expect(table).not.toHaveTextContent("Restringido");
  });

  it("keeps the name of the record when only other fields are restricted", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { name: "Conta Bradesco", pix_key: "[restricted]" },
        after: { name: "Conta Bradesco", pix_key: "[restricted]" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(await screen.findByRole("region", { name: "Quem e quando" })).toHaveTextContent(
      "RegistroParceiro · Conta Bradesco",
    );
  });

  it("tells a restricted value from an anonymized one by text, title, and icon", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "party.partner.purge",
        before: { name: "[anonymized]", pix_key: "[restricted]" },
        after: null,
        anonymized_at: "2026-10-15T12:00:05Z",
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await rowsOf("Dados apagados");
    const anonymized = within(rows[0]).getByText("Dado anonimizado");
    const restricted = within(rows[1]).getByText("Dado restrito");
    expect(anonymized).toHaveAttribute("title", ANONYMIZED_TITLE);
    expect(restricted).toHaveAttribute("title", RESTRICTED_TITLE);
    expect(anonymized).toHaveClass("italic");
    expect(restricted).toHaveClass("italic");
    expect(anonymized.querySelector("svg")).toHaveClass("lucide-eye-off");
    expect(restricted.querySelector("svg")).toHaveClass("lucide-lock");
    expect(rows[0]).not.toHaveTextContent("Dado restrito");
    expect(rows[1]).not.toHaveTextContent("Dado anonimizado");
  });

  it("hides the lock from screen readers and leaves the words readable", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { pix_key: "[restricted]" },
        after: { pix_key: "[restricted]" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const [row] = await rowsOf("O que mudou");
    const cells = within(row).getAllByRole("cell");
    expect(cells).toHaveLength(2);
    cells.forEach((cell) => {
      expect(cell).toHaveAccessibleName("Dado restrito");
      expect(cell.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
    });
    expect(within(row).getAllByText("Dado restrito")).toHaveLength(2);
  });

  it("keeps the raw saved data, with the marker, in the data for support", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { name: "Conta", pix_key: "[restricted]" },
        after: { name: "Conta", pix_key: "[restricted]" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    await userEvent.click(await screen.findByRole("button", { name: "Dados completos (para o suporte)" }));
    const before = screen.getByRole("region", { name: "Antes" });
    const after = screen.getByRole("region", { name: "Depois" });
    expect(before).toHaveTextContent('"pix_key": "[restricted]"');
    expect(after).toHaveTextContent('"pix_key": "[restricted]"');
    expect(within(before).queryByText("Dado restrito")).toBeNull();
  });

  it("shows text that only looks like the marker as it came, without calling it a change", async () => {
    const lookAlike = {
      note_a: "[Restricted]",
      note_b: " [restricted]",
      note_c: "[restricted] de novo",
      note_d: "restricted",
    };
    serveChangeRecord(aChangeRecord({ before: lookAlike, after: lookAlike }));
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(await screen.findByText("Nenhum campo mudou.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "Mostrar o que não mudou" }));
    const table = screen.getByRole("table", { name: "O que mudou" });
    expect(table).toHaveTextContent("[Restricted]");
    expect(table).toHaveTextContent("[restricted] de novo");
    expect(table).not.toHaveTextContent("Dado restrito");
  });

  it("shows a change on a phone as one block per field, with the lock on both lines", async () => {
    setViewportWidth(360);
    serveChangeRecord(
      aChangeRecord({
        before: { name: "Conta", pix_key: "[restricted]" },
        after: { name: "Conta", pix_key: "[restricted]" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const list = await screen.findByRole("list", { name: "O que mudou" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(1);
    expect(within(items[0]).getByRole("heading", { level: 3, name: "Chave PIX" })).toBeInTheDocument();
    expect(items[0]).toHaveTextContent("AntesDado restritoDepoisDado restrito");
    expect(items[0]).not.toHaveClass("text-muted-foreground");
    within(items[0])
      .getAllByText("Dado restrito")
      .forEach((text) => expect(text).toHaveAttribute("title", RESTRICTED_TITLE));
    expect(list).not.toHaveTextContent("[restricted]");
  });

  it("has no serious accessibility violation with restricted values on a desktop", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { name: "[restricted]", pix_key: "[restricted]", holder: { document: "[restricted]" } },
        after: { name: "[restricted]", pix_key: "[restricted]", holder: { document: "[restricted]" } },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    await rowsOf("O que mudou");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious accessibility violation with restricted values on a phone", async () => {
    setViewportWidth(360);
    serveChangeRecord(
      aChangeRecord({
        before: { name: "[restricted]", pix_key: "[restricted]" },
        after: { name: "[restricted]", pix_key: "[restricted]" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    await screen.findByRole("list", { name: "O que mudou" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious accessibility violation with the support data open", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { name: "Conta", pix_key: "[restricted]" },
        after: { name: "Conta", pix_key: "[restricted]" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    await userEvent.click(await screen.findByRole("button", { name: "Dados completos (para o suporte)" }));
    await waitFor(() => expect(screen.getByRole("region", { name: "Antes" })).toBeInTheDocument());
    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("ChangeRecordsPage with restricted values", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
  });

  it("names the record by the last data when a purge has a restricted name", async () => {
    serveChangeRecords(() => [
      aChangeRecord({ action: "party.partner.purge", before: { name: "[restricted]" }, after: null }),
    ]);
    renderPage(<ChangeRecordsPage />);

    const table = await screen.findByRole("table", { name: "Registros de alterações" });
    const record = within(within(table).getAllByRole("row")[1]).getAllByRole("cell")[2];
    expect(record).toHaveTextContent("ParceiroDado restrito");
    expect(within(record).getByText("Dado restrito")).toHaveAttribute("title", RESTRICTED_TITLE);
  });

  it("keeps the real name when only other fields are restricted", async () => {
    serveChangeRecords(() => [
      aChangeRecord({
        before: { name: "Conta Bradesco", pix_key: "[restricted]" },
        after: { name: "Conta Bradesco", pix_key: "[restricted]" },
      }),
    ]);
    renderPage(<ChangeRecordsPage />);

    const table = await screen.findByRole("table", { name: "Registros de alterações" });
    const row = within(table).getAllByRole("row")[1];
    expect(row).toHaveTextContent("ParceiroConta Bradesco");
    expect(row).not.toHaveTextContent("Dado restrito");
  });

  it("tells a restricted name from an anonymized one in the same list", async () => {
    serveChangeRecords(() => [
      aChangeRecord({ id: "cr1", before: { name: "[restricted]" }, after: { name: "[restricted]" } }),
      aChangeRecord({ id: "cr2", action: "party.partner.purge", before: { name: "[anonymized]" }, after: null }),
    ]);
    renderPage(<ChangeRecordsPage />);

    const table = await screen.findByRole("table", { name: "Registros de alterações" });
    const rows = within(table).getAllByRole("row");
    const restrictedCell = within(rows[1]).getAllByRole("cell")[2];
    const anonymizedCell = within(rows[2]).getAllByRole("cell")[2];
    expect(within(restrictedCell).getByText("Dado restrito")).toHaveAttribute("title", RESTRICTED_TITLE);
    expect(restrictedCell).not.toHaveTextContent("Dado anonimizado");
    expect(within(anonymizedCell).getByText("Dado anonimizado")).toHaveAttribute("title", ANONYMIZED_TITLE);
    expect(anonymizedCell).not.toHaveTextContent("Dado restrito");
    expect(within(restrictedCell).getByText("Dado restrito").querySelector("svg")).toHaveAttribute(
      "aria-hidden",
      "true",
    );
  });

  it("shows a restricted name in the list item on a phone", async () => {
    setViewportWidth(360);
    serveChangeRecords(() => [aChangeRecord({ before: { name: "[restricted]" }, after: { name: "[restricted]" } })]);
    renderPage(<ChangeRecordsPage />);

    const list = await screen.findByRole("list", { name: "Registros de alterações" });
    expect(list).toHaveTextContent("Dado restrito");
    expect(within(list).getByText("Dado restrito")).toHaveAttribute("title", RESTRICTED_TITLE);
    expect(list).not.toHaveTextContent("[restricted]");
  });

  it("has no serious accessibility violation with a restricted name in the list", async () => {
    serveChangeRecords(() => [
      aChangeRecord({ before: { name: "[restricted]" }, after: { name: "[restricted]" } }),
      aChangeRecord({ id: "cr2", before: { name: "[anonymized]" }, after: null }),
    ]);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: "Registros de alterações" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious accessibility violation with a restricted name in the list on a phone", async () => {
    setViewportWidth(360);
    serveChangeRecords(() => [aChangeRecord({ before: { name: "[restricted]" }, after: { name: "[restricted]" } })]);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("list", { name: "Registros de alterações" });
    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("contrast of the restricted text", () => {
  const css = readFileSync(join(import.meta.dirname, "..", "..", "..", "app", "globals.css"), "utf8");
  const light = parseTokens(blockAfter(css, ":root {"));
  const dark = parseTokens(blockAfter(blockAfter(css, "@media screen and (prefers-color-scheme: dark) {"), ":root"));
  const pairs = [
    ["foreground", "background"],
    ["foreground", "accent"],
    ["muted-foreground", "background"],
    ["muted-foreground", "accent"],
  ] as const;

  it.each(pairs)("reads %s on %s at 4.5:1 or more, in light and dark", (foreground, background) => {
    for (const tokens of [light, dark]) {
      expect(contrastRatio(tokens[foreground], tokens[background])).toBeGreaterThanOrEqual(4.5);
    }
  });
});
