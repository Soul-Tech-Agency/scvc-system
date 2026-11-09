import { readFileSync } from "node:fs";

import { expect, type APIRequestContext, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./documents";
import { API_URL } from "./mock-api";

export const BACKEND_LOG = process.env.E2E_BACKEND_LOG;

const ANSI = new RegExp(`${String.fromCharCode(27)}\\[[0-9;]*m`, "g");

export type Person = {
  id: string;
  name: string;
  document: string;
  email: string;
  phone: string;
  mobile: string;
};

function codePattern(userId: string, purpose: "sign_up" | "login"): RegExp {
  return new RegExp(`user_id=${userId} purpose=${purpose} code="(\\d{6})"`, "g");
}

function codesOf(userId: string, purpose: "sign_up" | "login"): string[] {
  const text = readFileSync(BACKEND_LOG ?? "", "utf8").replace(ANSI, "");
  return [...text.matchAll(codePattern(userId, purpose))].map((match) => match[1]);
}

export function codesSent(userId: string, purpose: "sign_up" | "login"): number {
  return codesOf(userId, purpose).length;
}

export async function codeFor(
  userId: string,
  purpose: "sign_up" | "login",
  alreadySeen = 0,
): Promise<string> {
  let code: string | null = null;
  await expect
    .poll(
      () => {
        const codes = codesOf(userId, purpose);
        code = codes.length > alreadySeen ? (codes.at(-1) ?? null) : null;
        return code;
      },
      { timeout: 10_000 },
    )
    .not.toBeNull();
  return code ?? "";
}

export async function requestLoginCode(
  request: APIRequestContext,
  person: Person,
  contact: string,
): Promise<string> {
  const seen = codesSent(person.id, "login");
  let code = "";
  await expect(async () => {
    const asked = await request.post(`${API_URL}/auth/codes`, { data: { contact } });
    expect(asked.status()).toBe(202);
    code = await codeFor(person.id, "login", seen);
  }).toPass({ timeout: 150_000, intervals: [0, 65_000] });
  return code;
}

export function newPerson(label: string): Person {
  const suffix = `${label}-${Date.now().toString(36)}${Math.floor(Math.random() * 1000)}`;
  const mobile = randomMobile();
  return {
    id: "",
    name: "Pessoa de Teste",
    document: randomCpf(),
    email: `e2e-${suffix}@example.com`,
    phone: `+55${mobile}`,
    mobile,
  };
}

export async function registerViaApi(request: APIRequestContext, person: Person): Promise<Person> {
  const response = await request.post(`${API_URL}/users`, {
    data: {
      name: person.name,
      document: person.document,
      email: person.email,
      phone: person.phone,
      confirmation_channel: "email",
    },
  });
  expect(response.status()).toBe(201);
  const body = (await response.json()) as { data: { id: string } };
  return { ...person, id: body.data.id };
}

export async function logInViaApi(
  request: APIRequestContext,
  person: Person,
  contact: string,
  purpose: "sign_up" | "login",
): Promise<void> {
  const code =
    purpose === "login" ? await requestLoginCode(request, person, contact) : await codeFor(person.id, purpose);
  const created = await request.post(`${API_URL}/auth/sessions`, { data: { contact, code } });
  expect(created.status()).toBe(201);
}

export async function typeCode(page: Page, code: string): Promise<void> {
  await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill(code);
}
