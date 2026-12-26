import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { invoiceKeys } from "@/lib/records/invoices";
import { aCompany, anInvoice } from "@/test/factories";
import { resetNavigation, router } from "@/test/navigation";
import { describeRegisterRetries, hold, press, serveRegister, type RegisterCase } from "@/test/register-retries";
import { renderWithProviders } from "@/test/render";

import { InvoiceAttachPage } from "./invoice-attach-form";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

async function chooseXml(name: string) {
  await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], name));
  await press("Continuar");
  await screen.findByRole("heading", { level: 2, name: "A que se refere (opcional)" });
}

const note: RegisterCase = {
  path: "/invoices",
  data: {
    data: anInvoice({ id: "new-note", direction: "received", issue: null }),
    ignored: [],
    restored: false,
  },
  page: <InvoiceAttachPage />,
  submit: "Anexar nota",
  done: "Nota anexada.",
  link: { name: "Ver notas (abre em outra aba)", href: "/fiscal/notas" },
  detail: "/fiscal/notas/new-note",
  cached: invoiceKeys.detail("new-note"),
  list: null,
  another: null,
  refreshed: [invoiceKeys.lists()],
  serve: () => undefined,
  fill: () => chooseXml("nota.xml"),
  edit: async () => {
    await press("Voltar");
    await chooseXml("outra.xml");
  },
};

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([note]);

it("starts clean in another company, which hears nothing of the note saved in the first", async () => {
  const world = serveRegister(note.path, note.data);
  const success = vi.spyOn(notify, "success");
  const release = hold(world);
  const inCompany = (id: string) => (
    <NuqsTestingAdapter hasMemory>
      <ActiveCompanyProvider
        value={{ company: aCompany({ id }), membership: { member_id: "m1", role: "owner", permissions: [] }, userId: "u1" }}
      >
        <InvoiceAttachPage />
      </ActiveCompanyProvider>
    </NuqsTestingAdapter>
  );
  const { queryClient, rerender } = renderWithProviders(inCompany("c1"));
  await note.fill();
  await press(note.submit);
  await waitFor(() => expect(world.sent).toHaveLength(1));

  act(() => setActiveCompanyId("c2"));
  rerender(inCompany("c2"));
  expect(await screen.findByLabelText("XML da nota (opcional)")).toBeInTheDocument();
  release();
  await waitFor(() => expect(queryClient.isMutating()).toBe(0));
  expect(success).not.toHaveBeenCalled();
  expect(router.push).not.toHaveBeenCalled();

  await note.fill();
  await press(note.submit);
  await waitFor(() => expect(success).toHaveBeenCalledTimes(1));
  expect(world.sent.map(({ company }) => company)).toEqual(["c1", "c2"]);
  expect(world.sent[1].key).not.toBe(world.sent[0].key);
});
