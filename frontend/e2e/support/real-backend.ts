import { readFileSync } from "node:fs";

import { expect, test, type APIRequestContext, type Page } from "@playwright/test";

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

// The API holds a code back, still answering 202, when the contact got one in the last minute
// (1/min and 5/h per contact). Only that silent hold and a 429 are retried; any other status fails.
const CODE_HOLD_WAIT_MS = 65_000;

export async function hasNewCode(userId: string, seen: number): Promise<boolean> {
  try {
    await expect.poll(() => codesSent(userId, "login"), { timeout: 3_000 }).toBeGreaterThan(seen);
    return true;
  } catch {
    return false;
  }
}

export async function requestLoginCode(
  request: APIRequestContext,
  person: Person,
  contact: string,
): Promise<string> {
  const seen = codesSent(person.id, "login");
  for (let attempt = 0; ; attempt += 1) {
    const asked = await request.post(`${API_URL}/auth/codes`, { data: { contact } });
    if (asked.status() !== 429) {
      expect(asked.status()).toBe(202);
      if (await hasNewCode(person.id, seen)) return codeFor(person.id, "login", seen);
    }
    expect(attempt, "the login code was held back on every attempt").toBeLessThan(2);
    await new Promise((resolve) => setTimeout(resolve, CODE_HOLD_WAIT_MS));
  }
}

const LIMIT_WINDOW_MS = 61_000;
const LIMITED_REQUEST =
  /^(\S+) .*(?:method=(?!OPTIONS)\S+ route=\/auth\/|method=POST route=\/(?:users|members|me\/contact-changes)\}).*request handled/gm;
const LIMITED_AT_START = 8;

export async function waitForAuthLimit(): Promise<void> {
  const text = readFileSync(BACKEND_LOG ?? "", "utf8").replace(ANSI, "");
  const times = [...text.matchAll(LIMITED_REQUEST)].map((match) => Date.parse(match[1])).sort((a, b) => a - b);
  const wait = (times.at(-LIMITED_AT_START - 1) ?? 0) + LIMIT_WINDOW_MS - Date.now();
  if (wait <= 0) return;
  test.setTimeout(test.info().timeout + wait);
  await new Promise((resolve) => setTimeout(resolve, wait));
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
  await waitForAuthLimit();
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

// A label without a name saves nothing: the server refuses it for the name, or first for not offering credit cards.
export async function skipUntilCreditCardsOffered(request: APIRequestContext, companyId: string): Promise<void> {
  const response = await request.post(`${API_URL}/card-labels`, {
    headers: { Origin: process.env.E2E_ORIGIN ?? "http://localhost:3100", "X-Company-Id": companyId },
    data: { name: "" },
  });
  const { error } = (await response.json()) as { error: { code: string } };
  expect(["credit_cards_not_offered", "invalid"]).toContain(error.code);
  const refused = error.code === "credit_cards_not_offered";
  if (refused) console.log(`SKIPPED, the server does not offer credit cards yet: ${test.info().title}`);
  test.skip(refused, "The server does not offer credit cards yet.");
}
