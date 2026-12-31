"use client";

import { TriangleAlert } from "lucide-react";

import { ConfirmDialog, type ConfirmDialogProps } from "@/components/shared/confirm-dialog";
import { NEW_TAB_TEXT } from "@/components/shared/record-combobox";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";
import { formatCount, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import type { Partner } from "@/lib/records/partners";

import {
  usePartnerOpenItems,
  type PartnerOpenCheck,
  type PartnerOpenItem,
  type PartnerOpenKind,
} from "../api/partner-open-items";
import { useRemovePartner } from "../api/partners";

const TEXTS = {
  checking: "Conferindo saldos, contas e contratos…",
  nothing:
    "Sem saldo no estoque, dívida de grão, compra ou venda sem preço, retirada sem taxa, conta ou contrato em aberto.",
  nothingOnFarm: "Sem saldo no estoque, dívida de grão, venda sem preço, conta ou contrato em aberto.",
  notChecked: "Crédito do cliente e adiantamento de contrato não são conferidos aqui.",
  intro: "Este parceiro ainda tem:",
  consequence:
    'Se você remover, isso continua no sistema, com "Parceiro removido" no lugar do nome, e não dá mais para lançar nada novo para ele.',
  stuckStock: "O estoque dele fica parado: não dá mais para lançar entrada, saída nem transferência.",
  refused: (checks: readonly PartnerOpenCheck[]) =>
    `Não foi possível conferir ${checkNames(checks)}, porque você não tem permissão para ver. Pode haver algo em aberto.`,
  failed: (checks: readonly PartnerOpenCheck[]) =>
    `Não foi possível conferir ${checkNames(checks)} agora. Pode haver algo em aberto.`,
  retry: "Tentar de novo",
};

const CHECK_NAMES: Record<PartnerOpenCheck, string> = {
  stock: "o estoque",
  purchases: "as compras de grão",
  sales: "as vendas",
  withdrawals: "as retiradas",
  titles: "as contas",
  contracts: "os contratos",
  service_contracts: "os contratos de serviço",
  partner_contracts: "os contratos de sócio",
};

function checkNames(checks: readonly PartnerOpenCheck[]): string {
  return new Intl.ListFormat("pt-BR", { type: "conjunction" }).format(checks.map((check) => CHECK_NAMES[check]));
}

const PENDING_IN_ALL = `situacao=pending&periodo=todos&safra=${ALL_HARVESTS_PARAM}`;

const contractsHref = (partnerId: string) => `/comercial/contratos?parceiro=${partnerId}&safra=${ALL_HARVESTS_PARAM}`;

const OPEN_ITEMS: Record<PartnerOpenKind, { one: string; many: string; href: (partnerId: string) => string }> = {
  balance: {
    one: "saldo no estoque",
    many: "saldos no estoque",
    href: (id) => `/estoque/saldos?dono=${id}&safra=${ALL_HARVESTS_PARAM}`,
  },
  grain_debt: {
    one: "dívida de grão",
    many: "dívidas de grão",
    href: (id) => `/estoque/dividas-de-grao?dono=${id}`,
  },
  unpriced_purchase: {
    one: "compra de grão sem preço",
    many: "compras de grão sem preço",
    href: (id) => `/comercial/compras?produtor=${id}&${PENDING_IN_ALL}`,
  },
  unpriced_sale: {
    one: "venda sem preço",
    many: "vendas sem preço",
    href: (id) => `/comercial/vendas?comprador=${id}&${PENDING_IN_ALL}`,
  },
  withdrawal_without_fee: {
    one: "retirada sem taxa",
    many: "retiradas sem taxa",
    href: (id) => `/comercial/retiradas?produtor=${id}&${PENDING_IN_ALL}`,
  },
  receivable: {
    one: "conta a receber em aberto",
    many: "contas a receber em aberto",
    href: (id) => `/financeiro/contas-a-receber?parceiro=${id}`,
  },
  payable: {
    one: "conta a pagar em aberto",
    many: "contas a pagar em aberto",
    href: (id) => `/financeiro/contas-a-pagar?parceiro=${id}`,
  },
  contract: {
    one: "contrato de compra ou venda aberto",
    many: "contratos de compra ou venda abertos",
    href: contractsHref,
  },
  sale_contract: {
    one: "contrato de venda aberto",
    many: "contratos de venda abertos",
    href: contractsHref,
  },
  service_contract: {
    one: "contrato de serviço aberto",
    many: "contratos de serviço abertos",
    href: (id) => `/comercial/contratos/servico?cliente=${id}&safra=${ALL_HARVESTS_PARAM}`,
  },
  seller_contract: {
    one: "contrato de sócio aberto, como vendedor",
    many: "contratos de sócio abertos, como vendedor",
    href: (id) => `/comercial/contratos-de-socios?socio=${id}&safra=${ALL_HARVESTS_PARAM}`,
  },
  buyer_contract: {
    one: "contrato de sócio aberto, como comprador",
    many: "contratos de sócio abertos, como comprador",
    href: (id) => `/comercial/contratos-de-socios?comprador=${id}&safra=${ALL_HARVESTS_PARAM}`,
  },
};

function itemText({ kind, count, amount }: PartnerOpenItem): string {
  const { one, many } = OPEN_ITEMS[kind];
  const text = `${formatCount(count)} ${count === 1 ? one : many}`;
  return amount === undefined ? text : `${text} (${formatMoney(amount)})`;
}

function OpenItemsNotice({
  partnerId,
  openItems: { items, refused, failed, isChecking, isFarm, retry },
}: {
  partnerId: string;
  openItems: ReturnType<typeof usePartnerOpenItems>;
}) {
  if (isChecking) return <p>{TEXTS.checking}</p>;
  if (items.length + refused.length + failed.length === 0) {
    return <p>{isFarm ? TEXTS.nothingOnFarm : TEXTS.nothing}</p>;
  }
  const hasStock = items.some(({ kind }) => kind === "balance" || kind === "grain_debt");
  return (
    <Alert variant="warning" role={undefined}>
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2 [&_p:not(:last-child)]:mb-0">
        {items.length > 0 ? (
          <>
            <p>{TEXTS.intro}</p>
            <ul className="flex list-disc flex-col gap-1 pl-5">
              {items.map((item) => (
                <li key={item.kind}>
                  <TextLink href={OPEN_ITEMS[item.kind].href(partnerId)} target="_blank">
                    {itemText(item)} <span className="sr-only">{NEW_TAB_TEXT}</span>
                  </TextLink>
                </li>
              ))}
            </ul>
            <p>{hasStock ? `${TEXTS.consequence} ${TEXTS.stuckStock}` : TEXTS.consequence}</p>
          </>
        ) : null}
        {refused.length > 0 ? <p>{TEXTS.refused(refused)}</p> : null}
        {failed.length > 0 ? (
          <>
            <p>{TEXTS.failed(failed)}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={retry}>
              {TEXTS.retry}
            </Button>
          </>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

export function RemovePartnerDialog({
  partner,
  open,
  onOpenChange,
  onRemoved,
  onCloseAutoFocus,
}: Pick<ConfirmDialogProps, "open" | "onOpenChange" | "onCloseAutoFocus"> & {
  partner: Partner | null;
  onRemoved: () => void;
}) {
  const remove = useRemovePartner();
  const partnerId = partner?.id ?? "";
  const openItems = usePartnerOpenItems(partnerId, open);
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Remover o parceiro ${partner?.name ?? ""}?`}
      description="Ele sai da lista de parceiros. Esta ação não pode ser desfeita."
      confirmLabel={openItems.items.length > 0 ? "Remover mesmo assim" : "Remover"}
      pendingLabel="Removendo…"
      confirmDisabled={openItems.isChecking}
      notice={
        <div role="status" className="flex flex-col gap-2 text-sm text-muted-foreground">
          <OpenItemsNotice partnerId={partnerId} openItems={openItems} />
          {openItems.isChecking ? null : <p>{TEXTS.notChecked}</p>}
        </div>
      }
      onCloseAutoFocus={onCloseAutoFocus}
      onConfirm={async () => {
        await remove.mutateAsync(partnerId);
        notify.success("Parceiro removido.");
        onRemoved();
      }}
    />
  );
}
