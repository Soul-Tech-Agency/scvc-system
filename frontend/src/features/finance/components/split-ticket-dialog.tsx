"use client";

import { useRouter } from "next/navigation";
import { useId, useState } from "react";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { LoadingState } from "@/components/shared/loading-state";
import { ChoiceOption } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";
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
import { RadioGroup } from "@/components/ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";

import type { Contract } from "../api/contracts";
import type { SaleListParams } from "../api/keys";
import { SEARCHED_SALES, useSplittableSales, type Sale } from "../api/sales";
import { ticketText } from "../lib/commercial";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { COMMERCIAL_PATHS, saleSplitPath } from "../lib/paths";
import { ALLOCATION_STATUS_TEXTS, kgAndSacks, kgText, partContractsText } from "../lib/sale-split";

const NEWEST_SALES = 20;

export const SPLIT_TICKET_TEXTS = {
  title: "Dividir ticket",
  description: "Escolha a venda do ticket. Você informa a parte deste contrato na tela seguinte.",
  buyer: "Comprador",
  onlyFree: "Só vendas com peso não alocado",
  sale: "Venda",
  choose: "Escolha a venda.",
  more: "Mostrando as 20 vendas mais recentes. Para uma mais antiga, abra a venda pela lista de vendas.",
  searched: `Procuramos só entre as ${SEARCHED_SALES} vendas mais recentes. Para uma mais antiga, abra a venda pela lista de vendas.`,
  salesList: "Abrir a lista de vendas",
  showAll: "Mostrar todas",
  next: "Continuar",
};

export function ticketSaleParams(contract: Contract, buyerId: string, onlyFree: boolean): SaleListParams {
  return {
    movement_kind: "exit",
    buyer_id: buyerId,
    product_id: contract.product_id,
    harvest_id: contract.harvest_id,
    ...(onlyFree ? { unallocated: true } : {}),
  };
}

export function ticketSaleTexts(sale: Sale): { label: string; description: string } {
  const origin = sale.ticket_id ? ticketText(sale.ticket_scale_code) : "Saída manual";
  const free =
    sale.unallocated_quantity > 0 || sale.allocations.length === 0
      ? `Não alocado ${kgAndSacks(sale.allocations.length === 0 ? sale.quantity : sale.unallocated_quantity)}`
      : ALLOCATION_STATUS_TEXTS.allocated;
  const { text, title } = partContractsText(sale);
  return {
    label: `${origin} · ${formatCalendarDate(sale.sold_on)} · ${kgText(sale.quantity)}`,
    description: text ? `${free} · em ${title ?? text}` : free,
  };
}

function SplitTicketForm({ contract, onCancel }: { contract: Contract; onCancel: () => void }) {
  const router = useRouter();
  const id = useId();
  const buyers = contract.buyers?.length
    ? contract.buyers
    : [{ partner_id: contract.partner_id, name: contract.partner_name, principal: true }];
  const [buyer, setBuyer] = useState(
    (buyers.find((each) => each.principal) ?? buyers[0])?.partner_id ?? contract.partner_id,
  );
  const [onlyFree, setOnlyFree] = useState(true);
  const [chosen, setChosen] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);
  const sales = useSplittableSales(ticketSaleParams(contract, buyer, onlyFree), NEWEST_SALES);
  const rows = sales.data?.rows;
  const buyerName = buyers.find((each) => each.partner_id === buyer)?.name ?? REMOVED_PARTNER_LABEL;
  const showAll = () => {
    setOnlyFree(false);
    setChosen(null);
  };

  const next = () => {
    if (chosen === null) {
      setMissing(true);
      return;
    }
    router.push(saleSplitPath(chosen, contract.id));
  };

  return (
    <>
      <div className="flex min-w-0 flex-col gap-4">
        {buyers.length > 1 ? (
          <div className="flex flex-col gap-2">
            <Label htmlFor={`${id}-buyer`}>{SPLIT_TICKET_TEXTS.buyer}</Label>
            <Select
              value={buyer}
              onValueChange={(value) => {
                setBuyer(value);
                setChosen(null);
              }}
            >
              <SelectTrigger id={`${id}-buyer`} className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {buyers.map((each) => (
                  <SelectItem key={each.partner_id} value={each.partner_id}>
                    {`${each.name ?? REMOVED_PARTNER_LABEL}${each.principal ? " (principal)" : ""}`}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        ) : null}
        <div className="flex min-h-11 items-center gap-2">
          <Checkbox
            id={`${id}-free`}
            checked={onlyFree}
            onCheckedChange={(checked) => {
              setOnlyFree(checked === true);
              setChosen(null);
            }}
          />
          <Label htmlFor={`${id}-free`}>{SPLIT_TICKET_TEXTS.onlyFree}</Label>
        </div>
        {sales.error && !rows ? (
          <ErrorAlert message={errorMessage(sales.error)} onRetry={() => void sales.refetch()} />
        ) : !rows ? (
          <LoadingState rows={2} mobileRows={2} />
        ) : rows.length === 0 ? (
          <div className="flex flex-col items-start gap-3">
            <p role="status" className="text-sm wrap-anywhere">
              {sales.data?.more
                ? SPLIT_TICKET_TEXTS.searched
                : onlyFree
                  ? `Nenhuma venda de ${buyerName} com peso não alocado nesta safra.`
                  : `Nenhuma venda de ${buyerName} nesta safra.`}
            </p>
            {sales.data?.more ? (
              <TextLink href={COMMERCIAL_PATHS.sales}>{SPLIT_TICKET_TEXTS.salesList}</TextLink>
            ) : null}
            {onlyFree ? (
              <Button type="button" variant="outline" onClick={showAll}>
                {SPLIT_TICKET_TEXTS.showAll}
              </Button>
            ) : null}
          </div>
        ) : (
          <div className="flex flex-col gap-2">
            <RadioGroup
              aria-label={SPLIT_TICKET_TEXTS.sale}
              aria-required
              value={chosen ?? ""}
              onValueChange={(value) => {
                setChosen(value);
                setMissing(false);
              }}
              className="gap-2"
            >
              {rows.map((sale) => (
                <ChoiceOption
                  key={sale.id}
                  option={{ value: sale.id, ...ticketSaleTexts(sale) }}
                  invalid={missing}
                  describedBy={missing ? `${id}-missing` : undefined}
                />
              ))}
            </RadioGroup>
            {missing ? <FieldErrorMessage id={`${id}-missing`} message={SPLIT_TICKET_TEXTS.choose} /> : null}
            {sales.data?.more ? (
              <p className="text-sm text-muted-foreground">
                {rows.length < NEWEST_SALES ? SPLIT_TICKET_TEXTS.searched : SPLIT_TICKET_TEXTS.more}
              </p>
            ) : null}
          </div>
        )}
      </div>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        {rows && rows.length > 0 ? (
          <Button type="button" onClick={next}>
            {SPLIT_TICKET_TEXTS.next}
          </Button>
        ) : null}
      </DialogFooter>
    </>
  );
}

export function SplitTicketDialog({
  open,
  onOpenChange,
  contract,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: Contract | null;
}) {
  return (
    <Dialog open={open && contract !== null} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{SPLIT_TICKET_TEXTS.title}</DialogTitle>
          <DialogDescription>{SPLIT_TICKET_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {contract ? <SplitTicketForm contract={contract} onCancel={() => onOpenChange(false)} /> : null}
      </DialogContent>
    </Dialog>
  );
}
