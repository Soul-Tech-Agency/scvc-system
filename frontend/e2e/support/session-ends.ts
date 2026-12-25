import type { Page } from "@playwright/test";

import type { Handlers } from "./mock-api";

const SESSION_CHECKS = ["GET /me", "GET /companies", "GET /company"];

export function sessionEndsOnUnauthorized(handlers: Handlers): Handlers {
  let ended = false;
  const wrapped: Handlers = {};
  for (const [key, handler] of Object.entries(handlers)) {
    wrapped[key] = async (request, params) => {
      const reply = await handler(request, params);
      if (reply.status === 401) ended = true;
      if (ended && SESSION_CHECKS.includes(key) && reply.status !== 401) {
        return {
          status: 401,
          body: { error: { code: "unauthenticated", message: "Sua sessão terminou. Entre de novo para continuar." } },
        };
      }
      return reply;
    };
  }
  return wrapped;
}

export async function checkTheCompanyLater(page: Page): Promise<void> {
  await page.evaluate(() => {
    const later = Date.now() + 60_000;
    Date.now = () => later;
    window.dispatchEvent(new Event("visibilitychange"));
  });
}
