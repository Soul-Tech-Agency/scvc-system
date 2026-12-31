"use client";

import type { ReactNode } from "react";

import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import type { StockBalance } from "@/lib/records/stock-balances";
import { formatQuantity, gramsToSacaHundredths } from "@/lib/units";

import { grainDebtsPath, newContractPath, partnerTicketsPath } from "../lib/paths";

export const PURCHASE_ABOVE_BALANCE = "purchase_above_balance";

const TEXTS = {
  missingTicket: "Falta entrar algum ticket dele?",
  seeTickets: "Ver tickets",
  stillComing: "O grão ainda vai chegar?",
  newContract: "Registre um contrato de compra.",
  seeDebts: "Ver dívidas de grão",
  newTab: "(abre em outra aba)",
};

export function producerBalanceText(grams: number, withoutHarvest: boolean): string {
  const quantity = formatQuantity(Math.abs(grams), "sc");
  return `${grams < 0 ? "Ele deve" : "O produtor tem"} ${quantity} ${withoutHarvest ? "sem safra" : "nesta safra"}.`;
}

function otherBalancesText(balances: readonly StockBalance[]): string {
  const places = balances.map(({ quantity, harvest_id, harvest_name }) => {
    const where = harvest_id === null ? "sem safra" : harvest_name ? `em ${harvest_name}` : "em outra safra";
    return `${formatQuantity(quantity, "sc")} ${where}`;
  });
  const list = new Intl.ListFormat("pt-BR", { type: "conjunction" }).format(places);
  return `Ele também tem ${list}. Faça uma compra para cada saldo.`;
}

export function OtherTabLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <TextLink href={href} target="_blank" rel="noopener" className="inline-flex min-h-6 items-center max-md:min-h-11">
      {children} <span className="sr-only">{TEXTS.newTab}</span>
    </TextLink>
  );
}

function Line({ children }: { children: ReactNode }) {
  return <span className="flex flex-wrap items-center gap-x-2">{children}</span>;
}

export function AboveBalanceOffers({
  producerId,
  productId,
  harvestId,
  quantity,
  available,
  balances,
  underContract,
  onBuy,
}: {
  producerId: string;
  productId: string;
  harvestId: string | null;
  quantity: number;
  available: number | null;
  balances: readonly StockBalance[];
  underContract: boolean;
  onBuy: (grams: number) => void;
}) {
  const canReadTickets = useCan("ticket:read");
  const canCreateContracts = useCan("contract:create");
  const elsewhere = balances.filter(
    (balance) => balance.harvest_id !== harvestId && gramsToSacaHundredths(balance.quantity) > 0,
  );
  return (
    <span className="flex flex-col items-start gap-1 tabular-nums">
      {available !== null && gramsToSacaHundredths(available) > 0 && available < quantity ? (
        <Button type="button" variant="outline" className="my-1 text-foreground" onClick={() => onBuy(available)}>
          {`Comprar ${formatQuantity(available, "sc")}`}
        </Button>
      ) : null}
      {available !== null && gramsToSacaHundredths(available) < 0 ? (
        <Line>
          {producerBalanceText(available, harvestId === null)}{" "}
          <OtherTabLink href={grainDebtsPath(producerId, productId, harvestId)}>{TEXTS.seeDebts}</OtherTabLink>
        </Line>
      ) : null}
      {elsewhere.length > 0 ? <span>{otherBalancesText(elsewhere)}</span> : null}
      <Line>
        {TEXTS.missingTicket}{" "}
        {canReadTickets ? <OtherTabLink href={partnerTicketsPath(producerId)}>{TEXTS.seeTickets}</OtherTabLink> : null}
      </Line>
      {underContract ? null : (
        <Line>
          {TEXTS.stillComing}{" "}
          {canCreateContracts ? (
            <OtherTabLink
              href={newContractPath({
                kind: "purchase",
                partner: producerId,
                product: productId,
                harvest: harvestId ?? undefined,
              })}
            >
              {TEXTS.newContract}
            </OtherTabLink>
          ) : (
            TEXTS.newContract
          )}
        </Line>
      )}
    </span>
  );
}
