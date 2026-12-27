import { readFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test } from "@playwright/test";

import { JOAO, ME_ID, aFile, aTask } from "@/features/tasks/test/factories";
import type { UploadOpenInput } from "@/lib/api/upload-paths";
import { aUser, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const UPLOAD_ID = "0c000000-0000-4000-8000-000000000001";
const EXPIRES_AT = "2026-11-27T17:30:00Z";

test("converts a real HEIC photo in a task, after a converter's download that failed", async ({ page }) => {
  const violations: string[] = [];
  page.on("console", (message) => {
    if (/Content Security Policy|Refused to/i.test(message.text())) violations.push(message.text());
  });
  const sent: Buffer[] = [];
  let files: ReturnType<typeof aFile>[] = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Ana Souza" }) }),
    "GET /tasks/*": () => ({
      status: 200,
      body: { data: aTask({ id: "task-1", status: "in_progress", responsibles: [JOAO], caller_is_responsible: true }) },
    }),
    "GET /tasks/*/steps": () => ({ status: 200, body: { data: [] } }),
    "GET /tasks/*/files": () => ({ status: 200, body: { data: files } }),
    "GET /tasks/*/timeline": () => ({ status: 200, body: { data: [], next_cursor: null } }),
    "GET /purchase-requests": () => ({ status: 200, body: pageOf([]) }),
    "POST /uploads": (request) => {
      const { purpose, size_bytes } = request.postDataJSON() as UploadOpenInput;
      return {
        status: 201,
        body: {
          data: {
            id: UPLOAD_ID,
            purpose,
            size_bytes,
            part_size: 1_048_576,
            parts_total: Math.ceil(size_bytes / 1_048_576),
            received: [],
            state: "open",
            expires_at: EXPIRES_AT,
          },
        },
      };
    },
    "PUT /uploads/*/parts/*": (request, [, part]) => {
      sent[Number(part) - 1] = request.postDataBuffer() ?? Buffer.alloc(0);
      return { status: 200, body: { data: { received: [Number(part)], state: "open", expires_at: EXPIRES_AT } } };
    },
    "POST /tasks/*/files": (request) => {
      const { file_name } = request.postDataJSON() as { file_name: string };
      const added = aFile({ kind: "photo", name: file_name, content_type: "image/jpeg" });
      files = [added];
      return { status: 201, body: { data: added } };
    },
  });
  await page.route("**/vendor/heic-to/**", (route) => route.abort(), { times: 1 });
  await page.goto("/tarefas/task-1");
  await waitForHydration(page);

  const section = page.getByRole("region", { name: "Arquivos" });
  await section.locator("input[type=file]").setInputFiles({
    name: "IMG_0001.HEIC",
    mimeType: "image/heic",
    buffer: readFileSync(join(__dirname, "assets", "sample.heic")),
  });
  const retry = section.getByRole("button", { name: "Tentar de novo o envio de IMG_0001.HEIC" });
  await expect(retry).toBeVisible();
  await expect(section.getByText(/A internet está fraca e a foto não foi preparada/).first()).toBeVisible();
  expect(sent).toHaveLength(0);
  await retry.click();

  await expect(section.getByRole("button", { name: "Ver IMG_0001.jpg" })).toBeVisible({ timeout: 60_000 });
  const jpeg = Buffer.concat(sent);
  expect([...jpeg.subarray(0, 3)]).toEqual([0xff, 0xd8, 0xff]);
  expect(jpeg.toString("latin1")).not.toContain("Exif");
  expect(violations).toEqual([]);
});
