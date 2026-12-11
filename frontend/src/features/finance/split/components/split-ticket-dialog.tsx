"use client";

import { useRouter } from "next/navigation";
import { useId, useState } from "react";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";

import type { SaleListParams } from "../../api/keys";
import { useSales, type Sale } from "../../api/sales";
import { saleSplitFieldsOf } from "../api/readers";
import { kgScText, kgText } from "../lib/split-lines";
import { saleSplitPath } from "./sale-contracts-section";

export const SPLIT_TICKET_TEXTS = {
  title: "Dividir ticket",
  description: "Escolha a venda do ticket. Você informa a parte deste contrato na tela seguinte.",
  buyer: "Comprador",
  onlyUnallocated: "Só vendas com peso não alocado",
  sale: "Venda do ticket",
  more: "Mostrando as 20 vendas mais recentes. Para uma mais antiga, abra a venda pela lista de vendas.",
  showAll: "Mostrar todas",
  next: "Continuar",
  allocated: "Alocada",
  manual: "Saída manual",
};

export const SPLIT_TICKET_PAGE_SIZE = 20;

type Buyer = { partner_id: string; name: string | null; principal: boolean };

export type SplitTicketContract = {
  id: string;
  partner_id: string;
  partner_name: string | null;
  product_id: string;
  harvest_id: string | null;
  buyers?: readonly Buyer[] | null;
};

function buyersOf(contract: SplitTicketContract): Buyer[] {
  const list = contract.buyers && contract.buyers.length > 0
    ? [...contract.buyers]
    : [{ partner_id: contract.partner_id, name: contract.partner_name, principal: true }];
  return list.sort((a, b) => Number(b.principal) - Number(a.principal));
}

export function saleOptionText(sale: Pick<Sale, "ticket_scale_code" | "sold_on" | "quantity">): string {
  const origin = sale.ticket_scale_code ? `Ticket ${sale.ticket_scale_code}` : SPLIT_TICKET_TEXTS.manual;
  return `${origin} · ${formatCalendarDate(sale.sold_on)} · ${kgText(sale.quantity)}`;
}

export function saleOptionLine(sale: Sale): string {
  const split = saleSplitFieldsOf(sale);
  const head = split.unallocated_quantity > 0 ? `Não alocado ${kgScText(split.unallocated_quantity)}` : SPLIT_TICKET_TEXTS.allocated;
  const numbers = split.allocations.map((allocation) => allocation.contract_number).filter(Boolean);
  return numbers.length > 0 ? `${head} · em ${numbers.join(", ")}` : head;
}

export function emptySalesText(buyer: string, onlyUnallocated: boolean): string {
  return onlyUnallocated
    ? `Nenhuma venda de ${buyer} com peso não alocado nesta safra.`
    : `Nenhuma venda de ${buyer} nesta safra.`;
}

function SalesChoice({
  contract,
  buyerId,
  onlyUnallocated,
  value,
  onChange,
  onShowAll,
  buyerName,
}: {
  contract: SplitTicketContract;
  buyerId: string;
  onlyUnallocated: boolean;
  value: string | null;
  onChange: (id: string) => void;
  onShowAll: () => void;
  buyerName: string;
}) {
  const params: SaleListParams & { unallocated?: boolean } = {
    buyer_id: buyerId,
    product_id: contract.product_id,
    ...(contract.harvest_id ? { harvest_id: contract.harvest_id } : {}),
    per_page: SPLIT_TICKET_PAGE_SIZE,
    page: 1,
    ...(onlyUnallocated ? { unallocated: true } : {}),
  };
  const sales = useSales(params);
  if (sales.isPending) {
    return (
      <div className="flex flex-col gap-2" aria-hidden="true">
        <Skeleton className="h-11 w-full" />
        <Skeleton className="h-11 w-full" />
      </div>
    );
  }
  if (sales.isError) return <ErrorAlert message={errorMessage(sales.error)} onRetry={() => void sales.refetch()} />;
  const rows = (sales.data?.data ?? []).filter(
    (sale) => sale.status !== "canceled" && sale.status !== "reverted" && sale.movement_kind !== "transfer",
  );
  if (rows.length === 0) {
    return (
      <div className="flex flex-col items-start gap-2">
        <p className="text-sm text-muted-foreground">{emptySalesText(buyerName, onlyUnallocated)}</p>
        {onlyUnallocated ? (
          <Button type="button" variant="outline" onClick={onShowAll}>
            {SPLIT_TICKET_TEXTS.showAll}
          </Button>
        ) : null}
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-2">
      <RadioGroup aria-label={SPLIT_TICKET_TEXTS.sale} value={value ?? ""} onValueChange={onChange} className="gap-1">
        {rows.map((sale) => (
          <Label key={sale.id} className="flex min-h-11 cursor-pointer items-start gap-3 rounded-md border p-2 font-normal">
            <RadioGroupItem value={sale.id} className="mt-1" />
            <span className="flex flex-col">
              <span className="tabular-nums">{saleOptionText(sale)}</span>
              <span className="text-xs text-muted-foreground tabular-nums">{saleOptionLine(sale)}</span>
            </span>
          </Label>
        ))}
      </RadioGroup>
      {(sales.data?.meta.total ?? 0) > SPLIT_TICKET_PAGE_SIZE ? (
        <p className="text-xs text-muted-foreground">{SPLIT_TICKET_TEXTS.more}</p>
      ) : null}
    </div>
  );
}

export function SplitTicketDialog({
  open,
  onOpenChange,
  contract,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: SplitTicketContract;
}) {
  const router = useRouter();
  const buyerId = useId();
  const onlyId = useId();
  const buyers = buyersOf(contract);
  const [buyer, setBuyer] = useState(buyers[0]?.partner_id ?? contract.partner_id);
  const [onlyUnallocated, setOnlyUnallocated] = useState(true);
  const [sale, setSale] = useState<string | null>(null);
  const buyerName = buyers.find((each) => each.partner_id === buyer)?.name ?? contract.partner_name ?? "";
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{SPLIT_TICKET_TEXTS.title}</DialogTitle>
          <DialogDescription>{SPLIT_TICKET_TEXTS.description}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-4">
          {buyers.length > 1 ? (
            <div className="flex flex-col gap-2">
              <Label htmlFor={buyerId}>{SPLIT_TICKET_TEXTS.buyer}</Label>
              <Select
                value={buyer}
                onValueChange={(next) => {
                  setBuyer(next);
                  setSale(null);
                }}
              >
                <SelectTrigger id={buyerId} className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {buyers.map((each) => (
                    <SelectItem key={each.partner_id} value={each.partner_id}>
                      {each.principal ? `${each.name ?? ""} (principal)` : (each.name ?? "")}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          ) : null}
          <div className="flex min-h-11 items-center gap-2">
            <Checkbox
              id={onlyId}
              checked={onlyUnallocated}
              onCheckedChange={(next) => {
                setOnlyUnallocated(next === true);
                setSale(null);
              }}
            />
            <Label htmlFor={onlyId}>{SPLIT_TICKET_TEXTS.onlyUnallocated}</Label>
          </div>
          <SalesChoice
            contract={contract}
            buyerId={buyer}
            onlyUnallocated={onlyUnallocated}
            value={sale}
            onChange={setSale}
            onShowAll={() => setOnlyUnallocated(false)}
            buyerName={buyerName}
          />
        </div>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={() => onOpenChange(false)} className="max-sm:h-11">
            {CANCEL_LABEL}
          </Button>
          <Button
            type="button"
            disabled={sale === null}
            className="max-sm:h-11"
            onClick={() => {
              if (sale) router.push(saleSplitPath(sale, contract.id));
            }}
          >
            {SPLIT_TICKET_TEXTS.next}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
