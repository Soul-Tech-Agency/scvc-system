import { expect, test } from "@playwright/test";

import { JOAO, ME_ID, aComment, aFile, aTask, anEntry, theComment } from "@/features/tasks/test/factories";
import { aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { dialogOverflow, horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test("comments and corrects the comment by keyboard, at every width", { tag: "@visual" }, async ({ page }) => {
  const task = aTask({ id: "task-1", status: "in_progress", responsibles: [JOAO] });
  const address = `https://loja.example/${"camera-".repeat(20)}`;
  let changedMeanwhile = false;
  let entries = [
    anEntry({ kind: "status", id: "s1", integration: true, status: { from: "to_do", to: "in_progress" } }),
    aComment("c0", `Ver ${address}`),
    anEntry(),
  ];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Ana Souza" }) }),
    "GET /tasks/*": () => ({ status: 200, body: { data: task } }),
    "GET /tasks/*/steps": () => ({ status: 200, body: { data: [] } }),
    "GET /tasks/*/files": () => ({ status: 200, body: { data: [aFile({ name: `${"orcamento-".repeat(20)}.pdf` })] } }),
    "GET /tasks/*/timeline": () => ({ status: 200, body: { data: entries, next_cursor: null } }),
    "GET /purchase-requests": () => ({ status: 200, body: pageOf([]) }),
    "POST /tasks/*/comments": (request) => {
      const added = aComment("c1", (request.postDataJSON() as { text: string }).text, {}, true);
      entries = [added, ...entries];
      return { status: 201, body: { data: theComment(added) } };
    },
    "PATCH /tasks/*/comments/*": (request) => {
      const { text } = request.postDataJSON() as { text: string };
      if (changedMeanwhile) {
        changedMeanwhile = false;
        entries = entries.map((entry) => (entry.id === "c1" ? aComment("c1", address, {}, true) : entry));
        return { status: 409, body: { error: { code: "conflict", message: "Este registro foi alterado por outra pessoa." } } };
      }
      const corrected = aComment("c1", text);
      corrected.comment = { text, edited_at: "2026-10-17T12:00:00Z", editable: true };
      entries = entries.map((entry) => (entry.id === "c1" ? corrected : entry));
      return { status: 200, body: { data: theComment(corrected) } };
    },
  });
  await page.goto("/tarefas/task-1");
  await waitForHydration(page);

  const history = page.getByRole("region", { name: "Histórico" });
  await expect(history.getByText("Integração mudou de A fazer para Em andamento")).toBeVisible();
  const field = history.getByRole("textbox", { name: "Escreva um comentário" });
  await field.fill("Entrega na terça");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(history.getByRole("listitem").first()).toContainText("Entrega na terça");
  await expect(field).toHaveValue("");
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  const edit = history.getByRole("button", { name: /^Editar o comentário/ });
  await edit.focus();
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Editar comentário" });
  await dialog.getByRole("textbox", { name: "Comentário" }).fill("Entrega na quarta");
  await dialog.getByRole("button", { name: "Salvar" }).press("Enter");
  await expect(history.getByText("Entrega na quarta")).toBeVisible();
  await expect(history.getByText(/ · Editado$/)).toBeVisible();
  await expect(edit).toBeFocused();
  await page.setViewportSize({ width: 320, height: 700 });
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  changedMeanwhile = true;
  await edit.click();
  await dialog.getByRole("textbox", { name: "Comentário" }).fill("Entrega na quinta");
  await dialog.getByRole("button", { name: "Salvar" }).click();
  await expect(dialog.getByText(`Texto atual: ${address}`)).toBeVisible();
  expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
  await dialog.getByRole("button", { name: "Salvar" }).click();
  await expect(history.getByText("Entrega na quinta")).toBeVisible();

  await page.getByRole("button", { name: /^Ações do arquivo/ }).click();
  await page.getByRole("menuitem", { name: "Remover" }).click();
  const question = page.getByRole("alertdialog", { name: /^Remover o arquivo/ });
  await expect(question).toBeVisible();
  expect(await dialogOverflow(question)).toBeLessThanOrEqual(0);
});
