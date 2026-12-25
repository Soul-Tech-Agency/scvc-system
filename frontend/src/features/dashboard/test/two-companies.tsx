import { screen } from "@testing-library/react";
import { HttpResponse } from "msw";
import type { ReactElement } from "react";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { useActiveCompanyId } from "@/lib/active-company";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import type { Card } from "../api/types";
import { aCard, aCatalog, aValue } from "./dashboard-factories";
import { CONFLICT_TEXT, EVALUATED_AT } from "./dashboard-server";

export const COMPANY_A = aCompany({ id: "01960000-0000-7000-8000-00000000000a", name: "Cerealista A" });
export const COMPANY_B = aCompany({ id: "01960000-0000-7000-8000-00000000000b", name: "Cerealista B" });

type Stored = { version: number; cards: Card[] };
export const READY_CARD = aCard(9, { title: "Card pronto" });

type Save = { companyId: string; body: Stored };

export function twoDashboards(cardsOfA: Card[], cardsOfB: Card[]) {
  const stored: Record<string, Stored> = {
    [COMPANY_A.id]: { version: 1, cards: cardsOfA },
    [COMPANY_B.id]: { version: 1, cards: cardsOfB },
  };
  const saves: Save[] = [];
  const fills: string[] = [];
  const gate = { save: Promise.resolve(), fill: Promise.resolve() };
  const companyOf = (request: Request) => request.headers.get("X-Company-Id") ?? "";

  server.use(
    http.get("/dashboard", ({ request, response }) => response(200).json({ data: stored[companyOf(request)] })),
    http.get("/dashboard/values", ({ request, response }) => {
      const { version, cards } = stored[companyOf(request)];
      return response(200).json({
        data: { version, evaluated_at: EVALUATED_AT, cards: cards.map((card) => aValue({ id: card.id })) },
      });
    }),
    http.get("/dashboard/catalog", ({ response }) => response(200).json({ data: aCatalog() })),
    http.post("/dashboard/preview", ({ response }) => response(200).json({ data: aValue() })),
    http.post("/dashboard/suggestions", async ({ request, response }) => {
      const companyId = companyOf(request);
      fills.push(companyId);
      await gate.fill;
      stored[companyId] = { version: stored[companyId].version + 1, cards: [READY_CARD] };
      return response(200).json({ data: stored[companyId], meta: { truncated: false } });
    }),
    http.put("/dashboard", async ({ request, response }) => {
      const companyId = companyOf(request);
      const body = (await request.json()) as Stored;
      saves.push({ companyId, body });
      await gate.save;
      if (body.version !== stored[companyId].version) {
        return HttpResponse.json({ error: { code: "conflict", message: CONFLICT_TEXT } }, { status: 409 }) as never;
      }
      stored[companyId] = { version: body.version + 1, cards: body.cards };
      return response(200).json({ data: stored[companyId] });
    }),
  );

  return {
    saves,
    fills,
    titlesOf: (companyId: string) => stored[companyId].cards.map((card) => card.title),
    holdSaves() {
      let release = () => {};
      gate.save = new Promise<void>((resolve) => (release = resolve));
      return () => release();
    },
    holdFills() {
      let release = () => {};
      gate.fill = new Promise<void>((resolve) => (release = resolve));
      return () => release();
    },
  };
}

function Shell({ children }: { children: ReactElement }) {
  const company = useActiveCompanyId() === COMPANY_B.id ? COMPANY_B : COMPANY_A;
  return (
    <ActiveCompanyProvider
      value={{ company, membership: { member_id: "m1", role: "owner", permissions: [] }, userId: "u1" }}
    >
      <p>{company.name}</p>
      {children}
    </ActiveCompanyProvider>
  );
}

export function renderInTheShell(ui: ReactElement) {
  return renderWithProviders(<Shell>{ui}</Shell>);
}

export function cardTitles(): (string | null)[] {
  return screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
}
