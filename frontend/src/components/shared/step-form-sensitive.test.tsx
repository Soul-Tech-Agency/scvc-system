import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { DRAFT_PREFIX } from "@/lib/drafts";
import {
  HARNESS_DEFAULTS,
  harnessKey,
  relaxTimeouts,
  renderStepForm,
  type HarnessValues,
} from "@/test/step-form-harness";

relaxTimeouts();

const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
const textbox = (name: string | RegExp) => screen.getByRole("textbox", { name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });

const CPF_MASKED = "529.982.247-25";
const CPF_DIGITS = "52998224725";
const CNPJ_ALPHANUMERIC = "12.ABC.345/01DE-35";
const CNPJ_COMPACT = "12ABC34501DE35";
const PIX_EMAIL = "pedro.souza@fazenda.com.br";
const PIX_PHONE = "+5514999991111";
const PIX_RANDOM = "123e4567-e89b-12d3-a456-426614174000";
const BRANCH = "1234-5";
const ACCOUNT = "123456-7";
const CODE = "654321";
const FILE_NAME = "nota-fiscal.xml";

type Kind = {
  kind: string;
  label: string;
  values: Partial<HarnessValues>;
  secrets: string[];
};

const KINDS: Kind[] = [
  { kind: "a CPF", label: "CPF ou CNPJ", values: { document: CPF_MASKED }, secrets: [CPF_MASKED, CPF_DIGITS] },
  {
    kind: "an alphanumeric CNPJ",
    label: "CPF ou CNPJ",
    values: { document: CNPJ_ALPHANUMERIC },
    secrets: [CNPJ_ALPHANUMERIC, CNPJ_COMPACT],
  },
  { kind: "a PIX key that is an e-mail", label: "Chave PIX", values: { pix_key: PIX_EMAIL }, secrets: [PIX_EMAIL] },
  { kind: "a PIX key that is a phone", label: "Chave PIX", values: { pix_key: PIX_PHONE }, secrets: [PIX_PHONE, "14999991111"] },
  { kind: "a random PIX key", label: "Chave PIX", values: { pix_key: PIX_RANDOM }, secrets: [PIX_RANDOM] },
  { kind: "the bank's branch", label: "Agência", values: { bank: { branch: BRANCH, number: "" } }, secrets: [BRANCH] },
  {
    kind: "the bank's account number",
    label: "Número da conta",
    values: { bank: { branch: "", number: ACCOUNT } },
    secrets: [ACCOUNT],
  },
  { kind: "a secret code", label: "Código", values: { code: CODE }, secrets: [CODE] },
  {
    kind: "a chosen file",
    label: "Arquivo",
    values: { attachment: new File(["<xml>segredo</xml>"], FILE_NAME, { type: "text/xml" }) },
    secrets: [FILE_NAME, "segredo"],
  },
];

function everythingInTheBrowser(): string {
  const entries: Record<string, string | null> = {};
  for (const store of [window.sessionStorage, window.localStorage]) {
    for (let index = 0; index < store.length; index += 1) {
      const key = store.key(index) ?? "";
      entries[`${store === window.sessionStorage ? "session" : "local"}:${key}`] = store.getItem(key);
    }
  }
  return JSON.stringify(entries) + document.cookie + window.location.href + JSON.stringify(window.history.state);
}

describe("the draft never holds a sensitive field", () => {
  it.each(KINDS)("leaves out $kind and still keeps the rest", async ({ values, secrets, label }) => {
    renderStepForm({ defaults: values });
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");

    window.dispatchEvent(new Event("pagehide"));

    const raw = window.sessionStorage.getItem(harnessKey());
    expect(raw).not.toBeNull();
    for (const secret of secrets) {
      expect(raw).not.toContain(secret);
      expect(everythingInTheBrowser()).not.toContain(secret);
    }
    const stored = JSON.parse(raw ?? "{}");
    expect(stored.values.name).toBe("Pedro");
    expect(stored.omitted).toHaveLength(1);
    expect(stored.omitted[0]).toBe(
      { "CPF ou CNPJ": "document", "Chave PIX": "pix_key", "Agência": "bank.branch", "Número da conta": "bank.number", "Código": "code", "Arquivo": "attachment" }[label],
    );
  });

  it("leaves out every sensitive value typed along the steps, from every place the browser keeps data", async () => {
    const file = new File(["<xml>segredo</xml>"], FILE_NAME, { type: "text/xml" });
    renderStepForm();
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), CPF_MASKED);
    await userEvent.click(button("Continuar"));
    await heading("A conta");
    await userEvent.type(textbox("Chave PIX"), PIX_EMAIL);
    await userEvent.type(textbox("Agência"), BRANCH);
    await userEvent.type(textbox("Número da conta"), ACCOUNT);
    await userEvent.type(textbox("Código"), CODE);
    await userEvent.upload(screen.getByLabelText("Arquivo"), file);

    window.dispatchEvent(new Event("pagehide"));

    const browser = everythingInTheBrowser();
    for (const secret of [CPF_MASKED, CPF_DIGITS, PIX_EMAIL, BRANCH, ACCOUNT, CODE, FILE_NAME, "segredo"]) {
      expect(browser).not.toContain(secret);
    }
    const stored = JSON.parse(window.sessionStorage.getItem(harnessKey()) ?? "{}");
    expect(stored).toMatchObject({ step: "conta", furthest: "conta", values: { name: "Pedro" } });
    expect(stored.omitted).toEqual(["document", "pix_key", "bank.branch", "bank.number", "code", "attachment"]);
    for (const name of ["document", "pix_key", "code", "attachment"]) {
      expect(stored.values).not.toHaveProperty(name);
    }
    expect(stored.values.bank).toEqual({});
    expect(window.localStorage.getItem(harnessKey())).toBeNull();
  });

  it("writes a draft under the user, company, and form, and under no other key", async () => {
    renderStepForm();
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");

    window.dispatchEvent(new Event("pagehide"));

    const keys = Array.from({ length: window.sessionStorage.length }, (_, index) => window.sessionStorage.key(index));
    expect(keys).toEqual([harnessKey()]);
    expect(keys[0]?.startsWith(DRAFT_PREFIX)).toBe(true);
    expect(window.localStorage.length).toBe(0);
  });

  it("names each field that stayed out on the notice, never its value, and asks for the files apart", async () => {
    const file = new File(["<xml>segredo</xml>"], FILE_NAME, { type: "text/xml" });
    const first = renderStepForm();
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), CPF_DIGITS);
    await userEvent.click(button("Continuar"));
    await heading("A conta");
    await userEvent.type(textbox("Chave PIX"), PIX_RANDOM);
    await userEvent.type(textbox("Agência"), BRANCH);
    await userEvent.type(textbox("Número da conta"), ACCOUNT);
    await userEvent.type(textbox("Código"), CODE);
    await userEvent.upload(screen.getByLabelText("Arquivo"), file);
    window.dispatchEvent(new Event("pagehide"));
    first.unmount();

    renderStepForm();

    await heading("A conta");
    const notice = screen.getByText("Recuperamos o que você digitou.").closest("[role=status]");
    expect(notice).not.toBeNull();
    expect(
      within(notice as HTMLElement).getByText(
        "Por segurança, não guardamos: CPF ou CNPJ, Chave PIX, Agência, Número da conta, Código. Preencha de novo.",
      ),
    ).toBeInTheDocument();
    expect(
      within(notice as HTMLElement).getByText("Por segurança, não guardamos os arquivos. Escolha de novo."),
    ).toBeInTheDocument();
    for (const secret of [CPF_DIGITS, PIX_RANDOM, BRANCH, ACCOUNT, CODE, FILE_NAME]) {
      expect(document.body).not.toHaveTextContent(secret);
    }
    expect(textbox("Chave PIX")).toHaveValue("");
    expect(textbox("Agência")).toHaveValue("");
    expect(textbox("Número da conta")).toHaveValue("");
    expect(textbox("Código")).toHaveValue("");
  });

  it("says nothing about what stayed out when no sensitive field had a value", async () => {
    const first = renderStepForm();
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    window.dispatchEvent(new Event("pagehide"));
    first.unmount();

    renderStepForm();

    await heading("O parceiro");
    expect(screen.getByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(screen.queryByText(/Por segurança/)).not.toBeInTheDocument();
    expect(textbox("Nome")).toHaveValue("Pedro");
  });

  it("writes nothing for a form that is not dirty", async () => {
    renderStepForm({ defaults: { ...HARNESS_DEFAULTS, document: CPF_MASKED } });
    await heading("O parceiro");

    window.dispatchEvent(new Event("pagehide"));

    expect(window.sessionStorage.length).toBe(0);
  });
});
