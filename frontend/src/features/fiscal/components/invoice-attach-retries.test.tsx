import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { invoiceKeys } from "@/lib/records/invoices";
import { anInvoice } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";
import { describeRegisterRetries, press, type RegisterCase } from "@/test/register-retries";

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
  list: "/fiscal/notas",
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
