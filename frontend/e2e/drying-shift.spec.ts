import { expect, test } from "@playwright/test";

import { CARLOS, MARIA, ME_ID, aDryer, aShift } from "@/features/drying/test/factories";
import { aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test("opens the day shift of the only dryer with one tap, accessible at every width", { tag: "@visual" }, async ({ page }) => {
  let body: unknown = null;
  const shift = aShift({ id: "shift-9" });
  await page.clock.setFixedTime(new Date("2026-03-15T09:12:00-03:00"));
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Carlos Souza" }) }),
    "GET /dryers": () => ({ status: 200, body: pageOf([aDryer()]) }),
    "GET /member-names": () => ({ status: 200, body: pageOf([CARLOS, MARIA]) }),
    "POST /drying-shifts": (request) => {
      body = request.postDataJSON();
      return { status: 201, body: { data: shift } };
    },
    "GET /drying-shifts/*": () => ({ status: 200, body: { data: shift } }),
  });
  await page.goto("/secagem/turnos/novo");
  await waitForHydration(page);

  await expect(page.getByRole("combobox", { name: "Secador" })).toHaveText(/Secador 1/);
  await expect(page.getByRole("radio", { name: "Dia" })).toBeChecked();
  await expect(page.getByRole("textbox", { name: "Data do turno" })).toHaveValue("15/03/2026");
  await expect(page.getByText("Operador: Carlos Souza (você)")).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  await page.getByRole("button", { name: "Abrir turno" }).click();
  await expect(page).toHaveURL(/\/secagem\/turnos\/shift-9$/);
  expect(body).toEqual({ dryer_id: "dryer-1", date: "2026-03-15", period: "day" });
});
