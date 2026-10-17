import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { PaymentAccountNewPage } from "../components/payment-account-form";
import {
  PARTNER_ID,
  aPixAccount,
  renderPartyPage,
  serveAccounts,
  servePartner,
} from "./payment-accounts";

type PaymentAccountData = components["schemas"]["PaymentAccountData"];

export const ACCOUNTS_PATH = `/parceiros/${PARTNER_ID}/contas-para-pagamento`;

export const textbox = (name: string | RegExp) => screen.getByRole("textbox", { name });
export const button = (name: string | RegExp) => screen.getByRole("button", { name });
export const radio = (name: string) => screen.getByRole("radio", { name });
export const stepHeading = (name: string) =>
  screen.findByRole("heading", { level: 2, name }, { timeout: 6_000 });

export function renderNewForm(membership?: ActiveCompany["membership"]) {
  return renderPartyPage(<PaymentAccountNewPage partnerId={PARTNER_ID} />, { membership });
}

export async function openNewForm(accounts: PaymentAccountData[] = [aPixAccount()]) {
  servePartner();
  serveAccounts(accounts);
  const view = renderNewForm();
  await stepHeading("Forma de pagamento");
  return view;
}

export function serveRegister(reply: (body: unknown) => Response | undefined = () => undefined) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/partners/{id}/payment-accounts", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      return reply(body) ?? response(201).json({ data: aPixAccount() });
    }),
  );
  return bodies;
}

export function failWith(status: number, code: string, message: string, field?: string) {
  return () =>
    Response.json({ error: { code, message, field: field ?? null } }, { status });
}

export async function paste(name: string, text: string) {
  await userEvent.click(textbox(name));
  await userEvent.paste(text);
}

export async function chooseKeyType(name: string) {
  await userEvent.click(screen.getByRole("combobox", { name: "Tipo da chave" }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

export async function fillBank() {
  await userEvent.click(radio("Conta bancária (TED)"));
  await paste("Banco (código)", "001");
  await paste("Agência", "0101");
  await paste("Número da conta", "12345-6");
  await userEvent.click(radio("Corrente"));
}

export async function fillPix(keyType: string, key: string) {
  await userEvent.click(radio("PIX"));
  await chooseKeyType(keyType);
  await paste("Chave PIX", key);
}

export async function continueToHolder() {
  await userEvent.click(button("Continuar"));
  await stepHeading("Titular e observações (opcional)");
}

export async function submitRegister() {
  await userEvent.click(button("Cadastrar conta para pagamento"));
}
