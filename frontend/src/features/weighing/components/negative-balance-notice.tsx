"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheck, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { Quantity } from "@/components/shared/formatted-values";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan, useCanAny } from "@/lib/account/active-company-context";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";
import { EVERY_MOVEMENT_CREATE, REGISTER_MOVEMENT } from "@/lib/permissions";
import { isGrain } from "@/lib/product-categories";
import { harvestText } from "@/lib/records/harvests";
import { coveringTransferHref, stockBalanceListQueryOptions } from "@/lib/records/stock-balances";
import { STOCK_BALANCES_PATH } from "@/lib/routes";

import type { Ticket } from "../api/tickets";
import { participantOf } from "../lib/ticket-view";

type NegativeBalance = NonNullable<Ticket["stock_negative_balance"]>;

function harvestPlace({ harvest_id, harvest_name }: NegativeBalance, grain: boolean): string {
  if (harvest_id === null) return grain ? ", sem safra" : "";
  return harvest_name === null ? ", em uma safra já removida" : `, na ${harvestText(harvest_name)}`;
}

function waysToCover(ownStock: boolean, buysGrain: boolean): string {
  if (!ownStock) return "a entrada que faltou, a venda da empresa para ele ou uma transferência de outro parceiro";
  return buysGrain
    ? "a entrada que faltou, uma compra de grão ou uma transferência de outro saldo"
    : "a entrada que faltou ou uma transferência de outro saldo";
}

export function NegativeBalanceNotice({
  ticket,
  negative,
  ownerText,
  productText,
}: {
  ticket: Ticket;
  negative: NegativeBalance;
  ownerText: string;
  productText: string;
}) {
  const canSeeBalance = useCan("stock_balance:read");
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  const canTransfer = useCan(EVERY_MOVEMENT_CREATE);
  const buysGrain = useActiveCompany()?.company.kind === "grain_merchant";
  const producer = participantOf(ticket, "producer");
  const moved = negative.of ?? {
    own_stock: producer?.own_stock === true,
    partner_id: producer?.partner_id ?? null,
    partner_name: ownerText,
    product_id: ticket.product?.product_id ?? null,
    product_name: productText,
    product_category: ticket.product?.product_category ?? null,
  };
  const { own_stock: ownStock, partner_id: ownerId, product_id: productId } = moved;
  const grain = isGrain(moved.product_category);
  const known = productId !== null && (ownStock || ownerId !== null);
  const canOpen = canSeeBalance && known;
  const canCover = canTransfer && known;
  const today = useQuery({
    ...stockBalanceListQueryOptions({
      negative: true,
      product_id: productId ?? "",
      ...(ownStock ? { company_stock: true } : { owner_id: ownerId ?? "" }),
      ...(negative.harvest_id ? { harvest_id: negative.harvest_id } : grain ? { without_harvest: true } : {}),
      per_page: 1,
    }),
    enabled: canOpen,
  });
  const stillNegative = today.data ? today.data.meta.total > 0 : null;
  const balance = ownStock ? "estoque da companhia" : `saldo de ${moved.partner_name ?? "um parceiro removido"}`;
  const title = ownStock ? "O estoque da companhia ficou negativo" : "O saldo do produtor ficou negativo";

  const where = `${moved.product_name ?? "um produto removido"}${harvestPlace(negative, grain)}`;

  if (stillNegative === false) {
    return (
      <Alert variant="info" role={undefined} className="mt-2">
        <CircleCheck aria-hidden="true" />
        <AlertTitle>{title}</AlertTitle>
        <AlertDescription>{`Hoje o ${balance} não está negativo em ${where}.`}</AlertDescription>
      </Alert>
    );
  }

  const balanceHref = `${STOCK_BALANCES_PATH}?${new URLSearchParams({
    produto: productId ?? "",
    dono: ownStock ? "companhia" : (ownerId ?? ""),
    safra: negative.harvest_id ?? (grain ? "sem-safra" : ALL_HARVESTS_PARAM),
  })}`;
  const transferHref = coveringTransferHref({
    product_id: productId ?? "",
    owner_id: ownStock ? null : ownerId,
    harvest_id: negative.harvest_id,
    category: moved.product_category,
    quantity: today.data?.data[0]?.quantity ?? null,
  });
  return (
    <Alert variant="warning" role={undefined} className="mt-2">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{title}</AlertTitle>
      <AlertDescription>
        {negative.quantity_kg === null ? (
          <p>{`Este ticket deixou negativo o ${balance} em ${where}.`}</p>
        ) : (
          <p>
            {`Este ticket deixou o ${balance} em `}
            <Quantity value={negative.quantity_kg} unit="kg" also={grain ? "sc" : undefined} layout="inline" />
            {` de ${where}.`}
          </p>
        )}
        <p>
          {`${stillNegative ? "Para cobrir" : "Se ainda não foi coberto"}, ${canRegister ? "registre" : "peça a quem lança no estoque"} ${waysToCover(ownStock, buysGrain)}.`}
        </p>
        {canCover || canOpen ? (
          <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
            {canCover ? (
              <Button asChild variant="outline" className="text-foreground max-sm:w-full">
                <Link href={transferHref}>Registrar transferência</Link>
              </Button>
            ) : null}
            {canOpen ? (
              <Button asChild variant="outline" className="text-foreground max-sm:w-full">
                <Link href={balanceHref}>Ver saldo</Link>
              </Button>
            ) : null}
          </div>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
