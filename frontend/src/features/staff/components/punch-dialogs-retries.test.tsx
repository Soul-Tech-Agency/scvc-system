import userEvent from "@testing-library/user-event";
import { act, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { resetNavigation } from "@/test/navigation";
import { describeRegisterRetries, finished, lose, open, press, serveRegister, type as fillIn, type RegisterCase } from "@/test/register-retries";

import { staffKeys } from "../api/keys";
import { EMPLOYEE_ID, aPunch } from "../test/factories";
import { PunchDialog } from "./punch-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

function AddDialog({ employeeId = EMPLOYEE_ID }: { employeeId?: string }) {
  const [open, setOpen] = useState(true);
  return (
    <PunchDialog
      action={{ kind: "add", date: "2026-10-16" }}
      open={open}
      onOpenChange={setOpen}
      employeeName="José da Silva"
      employeeId={employeeId}
      monthOpen
      onReload={() => undefined}
    />
  );
}

const addPunch: RegisterCase = {
  path: "/employees/{id}/time-punches",
  data: { data: aPunch("p9", "2026-10-16T20:30:00Z", { origin: "manager" }) },
  page: <AddDialog />,
  submit: "Incluir marcação",
  done: "Marcação incluída.",
  link: null,
  detail: null,
  list: null,
  another: null,
  refreshed: [staffKeys.all],
  serve: () => undefined,
  fill: async () => {
    await fillIn("Hora", "1730");
    await fillIn("Motivo", "Esqueceu de marcar a saída.");
  },
  edit: () => userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), " Avisou no dia."),
};

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([addPunch]);

it("asks beside the reason not to write about health", () => {
  open(addPunch.page);

  expect(screen.getByRole("textbox", { name: "Motivo" })).toHaveAccessibleDescription("Não escreva sobre doença ou saúde.");
});

it("keeps the key of a lost punch for its employee only", async () => {
  const world = serveRegister(addPunch.path, addPunch.data);
  const first = open(addPunch.page);
  await addPunch.fill();
  await lose(world, addPunch.submit);
  first.unmount();

  open(<AddDialog employeeId="01960000-0000-7000-8000-0000000000e9" />);
  await addPunch.fill();
  await press(addPunch.submit);
  await finished(addPunch);
  expect(world.sent[1].key).not.toBe(world.sent[0].key);
  expect(world.saved.size).toBe(2);
});

it("sends for the company the dialog shows when another tab changed it", async () => {
  const world = serveRegister(addPunch.path, addPunch.data);
  open(addPunch.page);
  await addPunch.fill();
  act(() => setActiveCompanyId("c2"));
  await press(addPunch.submit);
  await finished(addPunch);
  expect(world.sent[0].company).toBe("c1");
});
