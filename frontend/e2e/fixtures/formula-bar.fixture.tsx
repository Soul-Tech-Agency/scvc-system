import "./process-shim";

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState } from "react";

import type { Formula } from "@/features/dashboard/api/types";
import { FormulaBar } from "@/features/dashboard/components/formula-bar/formula-bar";
import type { Board } from "@/features/dashboard/lib/references";
import { aCard, aCatalog, cardId } from "@/features/dashboard/test/dashboard-factories";
import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { aCompany } from "@/test/factories";

import { mount } from "./mount";

const CATALOG = aCatalog();
const READABLE = { accounts: true, products: true, harvests: true };
const BOARD: Board = {
  cardId: cardId(9),
  cards: [
    aCard(1, { title: "Caixa" }),
    aCard(2, { title: "Caixa" }),
    aCard(3, { title: "Caixa (posição 1)" }),
    aCard(4, { title: "" }),
    aCard(5, { title: "" }),
  ],
};
const INITIAL: Formula = {
  op: "add",
  args: [{ op: "add", args: [{ card: cardId(1) }, { card: cardId(3) }] }, { card: cardId(5) }],
};
const COMPANY = {
  company: aCompany(),
  membership: { member_id: "01960000-0000-7000-8000-0000000000a1", role: "owner" as const, permissions: [] },
};

function Example() {
  const [formula, setFormula] = useState<Formula | null>(INITIAL);
  return (
    <>
      <h1>Componentes</h1>
      <FormulaBar
        formula={INITIAL}
        title="Total"
        format="auto"
        catalog={CATALOG}
        readable={READABLE}
        board={BOARD}
        onChange={setFormula}
      />
      <output data-testid="formula" className="sr-only">
        {JSON.stringify(formula)}
      </output>
    </>
  );
}

mount(
  <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
    <ActiveCompanyProvider value={COMPANY}>
      <Example />
    </ActiveCompanyProvider>
  </QueryClientProvider>,
);
