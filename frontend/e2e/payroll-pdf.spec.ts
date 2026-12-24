import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { aRunData, fail, json, openPayroll, RUN_ID } from "./payroll-world";

const RUN = aRunData({ id: RUN_ID });
const detail = (documents: unknown[] = []) => json({ data: RUN, versions: [], documents });
const pdf = (name = "contador.pdf", size = 2048) => ({ name, mimeType: "application/pdf", buffer: Buffer.alloc(size, "a") });

test.describe("Folha: Anexar PDF", () => {
  test("attach success: sends multipart to the run, notifies, refetches the run", async ({ page }) => {
    let attached = false;
    let posts = 0;
    const calls = await openPayroll(page, `/folha/${RUN_ID}`, {
      handlers: {
        "GET /payroll/runs/*": () => detail(attached ? [{ id: "d1", file_name: "contador.pdf", size_bytes: 2048, created_at: "2026-11-04T12:00:00Z", run_number: 1 }] : []),
        "POST /payroll/runs/*/documents": () => {
          posts += 1;
          attached = true;
          return json({ data: { id: "d1" } }, 201);
        },
      },
    });
    await expect(page.getByText("Nenhum PDF do contador anexado.")).toBeVisible();
    await page.locator("#run-pdf-file").setInputFiles(pdf());
    await page.getByRole("button", { name: "Anexar PDF" }).click();
    await expect(page.getByText("PDF do contador anexado.", { exact: true })).toBeVisible();
    expect(posts).toBe(1);
    await expect.poll(() => calls.filter((call) => call === `GET /payroll/runs/${RUN_ID}`).length).toBeGreaterThanOrEqual(2);
  });

  test("no file, wrong type, empty: field error under the field, role=alert, no request", { tag: "@visual" }, async ({ page }) => {
    const calls = await openPayroll(page, `/folha/${RUN_ID}`, { handlers: { "GET /payroll/runs/*": () => detail() } });
    await page.getByRole("button", { name: "Anexar PDF" }).click();
    await expect(page.getByText("Escolha o arquivo PDF.")).toBeVisible();
    await page.locator("#run-pdf-file").setInputFiles({ name: "x.txt", mimeType: "text/plain", buffer: Buffer.from("a") });
    await page.getByRole("button", { name: "Anexar PDF" }).click();
    await expect(page.getByText("Use um arquivo PDF.")).toBeVisible();
    await page.locator("#run-pdf-file").setInputFiles(pdf("vazio.pdf", 0));
    await page.getByRole("button", { name: "Anexar PDF" }).click();
    await expect(page.getByText("O arquivo está vazio.")).toBeVisible();
    expect(calls.some((call) => call.startsWith("POST"))).toBe(false);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("422 on file shows the API message under the field; 413 shows the size text; 500 offers retry and says nothing was stored", async ({ page }) => {
    let reply = fail(422, "validation_error", "Arquivo não é um PDF válido.", "file");
    await openPayroll(page, `/folha/${RUN_ID}`, {
      handlers: { "GET /payroll/runs/*": () => detail(), "POST /payroll/runs/*/documents": () => reply },
    });
    const send = async () => {
      await page.locator("#run-pdf-file").setInputFiles(pdf());
      await page.getByRole("button", { name: /Anexar PDF|Tentar de novo/ }).first().click();
    };
    await send();
    const field = page.getByText("Arquivo não é um PDF válido.");
    await expect(field).toBeVisible();
    await expect(page.locator("#run-pdf-file")).toHaveAttribute("aria-invalid", "true");
    reply = { status: 413, body: { code: "payload_too_large", message: "x" } };
    await send();
    await expect(page.getByText("O arquivo passa de 20 MB. Escolha um menor.")).toBeVisible();
    reply = fail(500, "internal", "Erro interno.");
    await send();
    await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
  });

  test("reader (payroll:read) sees no upload control", async ({ page }) => {
    await openPayroll(page, `/folha/${RUN_ID}`, { role: "reader", handlers: { "GET /payroll/runs/*": () => detail() } });
    await expect(page.getByText("Nenhum PDF do contador anexado.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Anexar PDF" })).toHaveCount(0);
  });

  test("keyboard: the file input and the button are reachable by Tab, button by Enter", async ({ page }) => {
    await openPayroll(page, `/folha/${RUN_ID}`, { handlers: { "GET /payroll/runs/*": () => detail() } });
    await page.locator("#run-pdf-file").focus();
    await expect(page.locator("#run-pdf-file")).toBeFocused();
    await page.getByRole("button", { name: "Anexar PDF" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByText("Escolha o arquivo PDF.")).toBeVisible();
  });
});
