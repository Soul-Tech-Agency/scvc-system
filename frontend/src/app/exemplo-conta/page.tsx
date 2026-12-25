"use client";

import { useSearchParams } from "next/navigation";
import { Suspense, useState } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { Catalog, Formula, MetricLeaf } from "@/features/dashboard/api/types";
import { RemoveCardDialog } from "@/features/dashboard/components/remove-card-dialog";
import { FormulaBar } from "@/features/dashboard/components/formula-bar/formula-bar";
import { aCard, aCatalog, aValue, BALANCE, cardId, IDS, PAYABLE, RECEIVABLE } from "@/features/dashboard/test/dashboard-factories";
import type { Board } from "@/features/dashboard/lib/references";
import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { aCompany } from "@/test/factories";

const n = (value: string): Formula => ({ const: value });
const LONG_ACCOUNT = "Cooperativa Agroindustrial Exemplo dos Produtores de Grãos do Norte Conta Movimento Principal";
const LONG_PRODUCT = "Semente de soja convencional tratada Exemplo safra especial peneira 6,5 milímetros";
const LONGEST: Catalog = aCatalog({
  accounts: [{ id: IDS.account, name: LONG_ACCOUNT }],
  products: aCatalog().products.map((product) => (product.id === IDS.soy ? { ...product, name: LONG_PRODUCT } : product)),
});
const ACCOUNT: MetricLeaf = { metric: "finance.account_balance", params: { account_id: IDS.account } };
const STOCK: MetricLeaf = {
  metric: "inventory.stock",
  params: { product_id: IDS.soy, harvest: "current", season: "first", owner: "third_parties", unit: "kg" },
};
const LONG: Formula = {
  fn: "if",
  args: [
    { cmp: "gt", args: [{ op: "add", args: [BALANCE, RECEIVABLE] }, n("150000.50")] },
    {
      fn: "round",
      args: [{ op: "div", args: [{ op: "sub", args: [{ fn: "sum", args: [BALANCE, RECEIVABLE, n("1234567.89")] }, PAYABLE] }, n("12")] }, n("2")],
    },
    { fn: "if_error", args: [{ op: "div", args: [STOCK, n("60")] }, n("0")] },
  ],
};
const TITLE = "Caixa projetado [2026]: soma de todas as contas; 50% à vista";
const BOARD: Board = {
  cardId: cardId(9),
  cards: [
    aCard(1, { title: TITLE, formula: { op: "add", args: [BALANCE, RECEIVABLE] } }),
    aCard(2, { title: "Folga", formula: { op: "sub", args: [{ card: cardId(1) }, PAYABLE] } }),
    aCard(3, { title: "Folga", formula: { op: "div", args: [{ card: cardId(1) }, n("2")] } }),
    aCard(4, { title: "Usa este", formula: { card: cardId(9) } }),
    aCard(9, { title: "Este card" }),
  ],
  values: [1, 2, 3].map((position) => aValue({ id: cardId(position), value: `${position}2340.55` })),
  unsaved: [cardId(2)],
};
const CASES: Record<string, { formula: Formula | null; catalog?: Catalog; accounts?: boolean; board?: Board }> = {
  cards: { formula: { op: "div", args: [{ card: cardId(1) }, { card: cardId(3) }] }, board: BOARD },
  vazia_cards: { formula: null, board: BOARD },
  removido: { formula: { op: "add", args: [{ card: cardId(20) }, BALANCE] }, board: BOARD },
  vazia: { formula: null },
  longa: { formula: LONG },
  nomes: { formula: { op: "add", args: [ACCOUNT, STOCK] }, catalog: LONGEST },
  oculto: { formula: { op: "sub", args: [ACCOUNT, PAYABLE] }, catalog: aCatalog({ accounts: [] }), accounts: false },
};
const COMPANY = {
  company: aCompany(),
  membership: { member_id: "01960000-0000-7000-8000-0000000000a1", role: "owner" as const, permissions: [] },
};

function Example() {
  const { formula, catalog, accounts = true, board } = CASES[useSearchParams().get("caso") ?? "vazia"];
  const [current, setCurrent] = useState(formula);
  const [removing, setRemoving] = useState(false);
  const [submitted, setSubmitted] = useState(false);
  const [bank] = useState(() => catalog ?? aCatalog());
  const [readable] = useState(() => ({ accounts, products: true, harvests: true }));
  return (
    <main className="mx-auto flex max-w-3xl flex-col gap-4 p-4">
      <h1 className="text-xl font-semibold">Exemplo com dados inventados</h1>
      <label className="flex flex-col gap-2 text-sm font-medium">
        Título
        <Input />
      </label>
      <FormulaBar
        formula={formula}
        title="Caixa projetado"
        format="auto"
        catalog={bank}
        readable={readable}
        board={board}
        submitted={submitted}
        onChange={setCurrent}
      />
      <Button className="self-start" onClick={() => setSubmitted(true)}>
        Salvar
      </Button>
      <Button variant="outline" className="self-start" onClick={() => setRemoving(true)}>
        Remover card
      </Button>
      <RemoveCardDialog
        open={removing}
        onOpenChange={setRemoving}
        card={BOARD.cards[0]}
        cards={BOARD.cards}
        onConfirm={() => {}}
      />
      <output data-testid="formula" className="sr-only">
        {JSON.stringify(current)}
      </output>
    </main>
  );
}

export default function ExamplePage() {
  return (
    <Suspense>
      <ActiveCompanyProvider value={COMPANY}>
        <Example />
      </ActiveCompanyProvider>
    </Suspense>
  );
}
