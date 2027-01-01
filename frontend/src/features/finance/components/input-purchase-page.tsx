"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Ban, CircleCheck, TriangleAlert, Undo2 } from "lucide-react";
import Link from "next/link";
import { useRef, useState, type RefObject } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { ReverseMovementDialog } from "@/components/shared/reverse-movement-dialog";
import { DateTime, Money, Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { OperationInvoices } from "@/components/shared/operation-invoices";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableFooter,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { productUnitSymbol } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";
import { INPUT_PURCHASE_UNDO_ASKS_REASON, movementKeys } from "@/lib/records/movements";
import { ANOTHER_MODULE_WINDOW, useWaitWindow } from "@/lib/wait-window";

import {
  inputPurchaseQueryOptions,
  type InputPurchase,
  type InputPurchaseItem,
} from "../api/input-purchases";
import { inputPurchaseKeys } from "../api/keys";
import { operationMovementParams, operationMovementsQueryOptions, type MovementPage } from "../api/stock";
import { UNKNOWN_UNIT_TEXT, awaitsAnyReceipt, deliveryLabel, undoneSentence } from "../lib/input-delivery";
import {
  INPUT_DELIVERY_LABELS,
  REMOVED_CATEGORY_LABEL,
  REMOVED_PRODUCT_LABEL,
  REMOVED_SUPPLIER_LABEL,
} from "../lib/labels";
import { invoicePath } from "../documents/lib/paths";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  OPERATION_PATHS,
  contractPath,
  freightPath,
  historyPath,
  operationMovementsPath,
  partnerPath,
  productPath,
  titleEditPath,
  titleHref,
} from "../lib/paths";
import { packagesText } from "../lib/seed-packages";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { unitCost } from "../lib/unit-cost";
import { useCanAll } from "../lib/use-can-all";
import { BlocksSkeleton, TitleSkeleton } from "./detail-parts";
import { InputPurchaseStatusBadge } from "./finance-badges";
import { DeliverySection, type UndoReceipt } from "./input-purchase-delivery";
import { InputPurchaseGuard } from "./input-purchase-guard";
import { InputPurchaseReverse, reversibleEntry } from "./input-purchase-reverse";
import { PURCHASE_REQUEST_TEXTS, PurchaseRequestValue } from "./purchase-request-value";
import { ReceiveInput } from "./receive-input-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { StatusBlock } from "./status-block";
import { TextLink } from "@/components/shared/text-link";

export const INPUT_PURCHASE_TEXTS = {
  title: "Compra de insumos",
  list: "Compras de insumos",
  listLower: "compras de insumos",
  registered: "Registrada",
  canceled: "Cancelada",
  reverted: "Desfeita",
  entriesDone: "O estoque registrou as entradas.",
  awaiting: "Aguardando o estoque: as entradas ainda não foram registradas. Costuma levar poucos segundos.",
  canceledText: "Esta compra foi cancelada e não gera conta a pagar. As entradas dela foram estornadas no estoque.",
  canceledUnreceivedText:
    "Esta compra foi cancelada e não gera conta a pagar. Nada dela tinha entrado no estoque.",
  revertedText:
    "O estoque estornou as entradas desta compra, mas a conta a pagar já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la.",
  seeTitle: "Ver a conta a pagar",
  seeMovements: "Ver os movimentos",
  about: "A compra",
  noteFreight: "na mesma nota",
  carrierFreight: "de uma transportadora",
  seeFreight: "Ver o frete",
  freightNote: "O custo por unidade já tem a parte do frete de cada item.",
  items: "Itens",
  itemsCaption: "Itens da compra",
  fix: "Como corrigir",
  fixRegistered: (canRedo: boolean) =>
    `Se digitou errado, ${
      canRedo ? "estorne a compra" : "peça a quem pode estornar a compra e registrar de novo"
    }: as entradas dela saem do estoque juntas, o financeiro cancela a compra e a conta a pagar fica como Estornada. O estoque só estorna se ainda tiver tudo o que entrou. Para mudar as parcelas ou a categoria da conta, edite a conta.`,
  fixRegisteredWithReason: (canRedo: boolean) =>
    `Se digitou errado, ${
      canRedo ? "estorne a compra" : "peça a quem pode estornar a compra e registrar de novo"
    }: tudo o que ela trouxe sai do estoque, a compra fica cancelada e a conta a pagar fica “Estornada”.${
      canRedo ? " Depois registre de novo." : ""
    } Para mudar as parcelas ou a categoria da conta, edite a conta.`,
  fixSettled:
    "A conta a pagar desta compra tem baixa. Estorne a baixa antes: com baixa, a compra não é desfeita.",
  fixCanceled: "Nada a corrigir: esta compra não vale.",
  fixReverted: "Estorne as baixas da conta a pagar.",
  reverse: "Estornar compra",
  editTitle: "Editar a conta",
  history: "Ver o histórico desta compra",
  more: "Mais ações",
};

export function registeredSentence(purchase: Pick<InputPurchase, "total" | "supplier_name">): string {
  return `A compra está registrada: ${formatMoney(purchase.total)} a pagar a ${purchase.supplier_name ?? REMOVED_SUPPLIER_LABEL}.`;
}

function hasEntries(page: MovementPage | undefined): boolean {
  return (page?.data ?? []).some((movement) => movement.kind === "entry" && movement.origin === "input_purchase");
}

function broughtNothing(purchase: InputPurchase): boolean {
  return purchase.delivery === "awaiting" || purchase.delivery === "not_received";
}

function expectsEntries(purchase: InputPurchase | undefined): boolean {
  return purchase?.status === "registered" && !purchase.undone && !broughtNothing(purchase);
}

function nothingEntered(purchase: InputPurchase): boolean {
  return purchase.awaits_delivery === true && !purchase.receipts?.length;
}

function UndoneLine({ purchase }: { purchase: InputPurchase }) {
  return purchase.undone ? <p className="whitespace-pre-line">{undoneSentence("Estornada", purchase.undone)}</p> : null;
}

function ItemQuantity({ item }: { item: InputPurchaseItem }) {
  const unit = productUnitSymbol(item.product_unit);
  if (!unit) return <span className="tabular-nums">{`${formatCount(item.quantity)} ${UNKNOWN_UNIT_TEXT}`}</span>;
  const packages = packagesText(item.quantity, item.package_grams);
  return (
    <>
      <Quantity value={item.quantity} unit={unit} />
      {packages ? (
        <>
          {" "}
          <span className="text-muted-foreground md:block">{`(${packages})`}</span>
        </>
      ) : null}
    </>
  );
}

function MissingGoods({ items }: { items: InputPurchaseItem[] }) {
  return items
    .filter((item) => (item.missing_quantity ?? 0) > 0)
    .map((item) => (
      <p key={item.line}>
        {`${INPUT_DELIVERY_LABELS.awaiting}: `}
        <ItemQuantity item={{ ...item, quantity: item.missing_quantity ?? 0, package_grams: null }} />
        {items.length > 1 ? ` de ${item.product_name ?? REMOVED_PRODUCT_LABEL}` : null}
      </p>
    ));
}

function ItemUnitCost({ item }: { item: InputPurchaseItem }) {
  const unit = productUnitSymbol(item.product_unit);
  if (!unit) return <Money value={null} />;
  return <Money value={unitCost(item.stock_cost, item.quantity, unit)} per={unit} />;
}

function ProductName({ item }: { item: InputPurchaseItem }) {
  const canRead = useCan("product:read");
  if (item.product_name === null) return <>{REMOVED_PRODUCT_LABEL}</>;
  if (!canRead || item.product_removed) return <>{item.product_name}</>;
  return <TextLink href={productPath(item.product_id)}>{item.product_name}</TextLink>;
}

function ItemsSection({ purchase }: { purchase: InputPurchase }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const priced = useCan("input_purchase:read");
  const noteFreight = priced && purchase.freight_id === null ? purchase.freight_value : null;
  return (
    <section aria-labelledby="itens" className="flex flex-col gap-3">
      <h2 id="itens" className="text-lg font-semibold">
        {INPUT_PURCHASE_TEXTS.items}
      </h2>
      {isDesktop ? (
        <div className="surface">
          <Table>
            <caption className="sr-only">{INPUT_PURCHASE_TEXTS.itemsCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                  Produto
                </TableHead>
                <TableHead scope="col" className={cn("bg-muted px-3 text-right", !priced && "rounded-tr-lg")}>
                  Quantidade
                </TableHead>
                {priced ? (
                  <>
                    <TableHead scope="col" className="bg-muted px-3 text-right">
                      Custo total
                    </TableHead>
                    <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right">
                      Custo por unidade
                    </TableHead>
                  </>
                ) : null}
              </TableRow>
            </TableHeader>
            <TableBody>
              {purchase.items.map((item, index) => (
                <TableRow key={`${item.product_id}-${index}`} className="h-10 hover:bg-transparent">
                  <TableCell className="px-3 whitespace-normal wrap-anywhere">
                    <ProductName item={item} />
                  </TableCell>
                  <TableCell className="px-3 text-right">
                    <ItemQuantity item={item} />
                  </TableCell>
                  {priced ? (
                    <>
                      <TableCell className="px-3 text-right">
                        <Money value={item.cost} />
                      </TableCell>
                      <TableCell className="px-3 text-right">
                        <ItemUnitCost item={item} />
                      </TableCell>
                    </>
                  ) : null}
                </TableRow>
              ))}
            </TableBody>
            {priced ? (
              <TableFooter>
                {noteFreight === null ? null : (
                  <TableRow className="hover:bg-transparent">
                    <TableHead scope="row" colSpan={2} className="px-3">
                      Frete
                    </TableHead>
                    <TableCell className="px-3 text-right">
                      <Money value={noteFreight} />
                    </TableCell>
                    <TableCell />
                  </TableRow>
                )}
                <TableRow className="hover:bg-transparent">
                  <TableHead scope="row" colSpan={2} className="px-3 font-semibold">
                    Total
                  </TableHead>
                  <TableCell className="px-3 text-right font-semibold">
                    <Money value={purchase.total} />
                  </TableCell>
                  <TableCell />
                </TableRow>
              </TableFooter>
            ) : null}
          </Table>
        </div>
      ) : (
        <ul aria-label={INPUT_PURCHASE_TEXTS.itemsCaption} className="flex flex-col gap-3">
          {purchase.items.map((item, index) => (
            <li key={`${item.product_id}-${index}`} className="flex flex-col gap-2 surface p-3">
              <h3 className="font-medium wrap-anywhere">
                <ProductName item={item} />
              </h3>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
                <dt className="text-muted-foreground">Quantidade</dt>
                <dd className="text-right">
                  <ItemQuantity item={item} />
                </dd>
                {priced ? (
                  <>
                    <dt className="text-muted-foreground">Custo total</dt>
                    <dd className="text-right">
                      <Money value={item.cost} />
                    </dd>
                    <dt className="text-muted-foreground">Custo por unidade</dt>
                    <dd className="text-right">
                      <ItemUnitCost item={item} />
                    </dd>
                  </>
                ) : null}
              </dl>
            </li>
          ))}
          {noteFreight === null ? null : (
            <li className="flex justify-between p-3">
              <span>Frete</span>
              <Money value={noteFreight} />
            </li>
          )}
          {priced ? (
            <li className="flex justify-between rounded-lg bg-muted/50 p-3 font-semibold">
              <span>Total</span>
              <Money value={purchase.total} />
            </li>
          ) : null}
        </ul>
      )}
      {!priced || purchase.freight_value === null ? null : (
        <p className="text-sm text-muted-foreground">{INPUT_PURCHASE_TEXTS.freightNote}</p>
      )}
    </section>
  );
}

function StatusLinks({ purchase, withMovements }: { purchase: InputPurchase; withMovements: boolean }) {
  const canSeeTitles = useCan("title:read");
  const canSeeMovements = useCan("movement:read");
  const links = [
    ...(canSeeTitles && purchase.title_id
      ? [{ href: titleHref(purchase.title_id, "payable"), label: INPUT_PURCHASE_TEXTS.seeTitle }]
      : []),
    ...(withMovements && canSeeMovements
      ? [
          {
            href: operationMovementsPath("input_purchase", purchase.id),
            label: INPUT_PURCHASE_TEXTS.seeMovements,
          },
        ]
      : []),
  ];
  if (links.length === 0) return null;
  return (
    <p className="flex flex-wrap gap-x-2">
      {links.map((link, index) => (
        <span key={link.href}>
          {index > 0 ? <span aria-hidden="true">{"· "}</span> : null}
          <Link href={link.href} className="font-medium">
            {link.label}
          </Link>
        </span>
      ))}
    </p>
  );
}

function PurchaseStatus({
  purchase,
  entries,
  timedOut,
  onRefresh,
  headingRef,
}: {
  purchase: InputPurchase;
  entries: boolean | null;
  timedOut: boolean;
  onRefresh: () => void;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const advice = useSettlementAdvice();
  if (purchase.status === "canceled") {
    return (
      <StatusBlock variant="default" icon={Ban} title={INPUT_PURCHASE_TEXTS.canceled} headingRef={headingRef}>
        <p>
          {nothingEntered(purchase) ? INPUT_PURCHASE_TEXTS.canceledUnreceivedText : INPUT_PURCHASE_TEXTS.canceledText}
        </p>
        <UndoneLine purchase={purchase} />
      </StatusBlock>
    );
  }
  if (purchase.status === "registered" && purchase.undone) {
    return (
      <StatusBlock variant="default" icon={Undo2} title={INPUT_PURCHASE_TEXTS.registered} headingRef={headingRef}>
        <UndoneLine purchase={purchase} />
        {timedOut ? <StillWaitingNotice who="O financeiro" onRefresh={onRefresh} /> : null}
      </StatusBlock>
    );
  }
  if (purchase.status === "reverted") {
    return (
      <StatusBlock variant="warning" icon={Undo2} title={INPUT_PURCHASE_TEXTS.reverted} headingRef={headingRef}>
        <p>{advice(INPUT_PURCHASE_TEXTS.revertedText)}</p>
        <StatusLinks purchase={purchase} withMovements={false} />
      </StatusBlock>
    );
  }
  return (
    <StatusBlock variant="success" icon={CircleCheck} title={INPUT_PURCHASE_TEXTS.registered} headingRef={headingRef}>
      <p>{`${registeredSentence(purchase)}${entries ? ` ${INPUT_PURCHASE_TEXTS.entriesDone}` : ""}`}</p>
      {broughtNothing(purchase) ? <MissingGoods items={purchase.items} /> : null}
      {purchase.delivery === "not_received" ? <p>{`${INPUT_DELIVERY_LABELS.not_received}.`}</p> : null}
      {entries !== false ? (
        <StatusLinks purchase={purchase} withMovements={entries === true} />
      ) : (
        <>
          <p>{INPUT_PURCHASE_TEXTS.awaiting}</p>
          {timedOut ? <StillWaitingNotice who="O estoque" onRefresh={onRefresh} /> : null}
        </>
      )}
    </StatusBlock>
  );
}

function StatusWithoutValues({
  purchase,
  headingRef,
}: {
  purchase: InputPurchase;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  if (purchase.status !== "registered") {
    const canceled = purchase.status === "canceled";
    return (
      <StatusBlock
        variant={canceled ? "default" : "warning"}
        icon={canceled ? Ban : Undo2}
        title={canceled ? INPUT_PURCHASE_TEXTS.canceled : INPUT_PURCHASE_TEXTS.reverted}
        headingRef={headingRef}
      >
        <UndoneLine purchase={purchase} />
      </StatusBlock>
    );
  }
  const label = deliveryLabel(purchase.delivery);
  const isMissing = purchase.delivery === "awaiting" || purchase.delivery === "partial";
  return (
    <StatusBlock
      variant={purchase.undone ? "default" : "success"}
      icon={purchase.undone ? Undo2 : CircleCheck}
      title={INPUT_PURCHASE_TEXTS.registered}
      headingRef={headingRef}
    >
      <UndoneLine purchase={purchase} />
      {isMissing ? <MissingGoods items={purchase.items} /> : label ? <p>{`${label}.`}</p> : null}
    </StatusBlock>
  );
}

function SupplierValue({ purchase }: { purchase: InputPurchase }) {
  const canRead = useCan("partner:read");
  if (purchase.supplier_name === null) return <>{REMOVED_SUPPLIER_LABEL}</>;
  if (!canRead) return <>{purchase.supplier_name}</>;
  return <TextLink href={partnerPath(purchase.supplier_id)}>{purchase.supplier_name}</TextLink>;
}

function FreightValue({ value, freightId }: { value: number; freightId: string | null }) {
  const canRead = useCan("freight:read");
  return (
    <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
      <span>
        <Money value={value} />
        {`, ${freightId === null ? INPUT_PURCHASE_TEXTS.noteFreight : INPUT_PURCHASE_TEXTS.carrierFreight}`}
      </span>
      {freightId !== null && canRead ? (
        <TextLink href={freightPath(freightId)}>{INPUT_PURCHASE_TEXTS.seeFreight}</TextLink>
      ) : null}
    </span>
  );
}

function BarterValue({ contractId }: { contractId: string }) {
  const canRead = useCan("contract:read");
  return (
    <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
      Paga em sacas pelo contrato
      {canRead ? <TextLink href={contractPath(contractId)}>Ver contrato</TextLink> : null}
    </span>
  );
}

function InputPurchaseView({
  purchase,
  movements,
  movementsLoaded,
  timedOut,
  onRefresh,
  onReversed,
  onReceiptReversed,
}: {
  purchase: InputPurchase;
  movements: MovementPage | undefined;
  movementsLoaded: boolean;
  timedOut: boolean;
  onRefresh: () => void;
  onReversed: () => void;
  onReceiptReversed: () => void;
}) {
  const priced = useCan("input_purchase:read");
  const canSeeTitles = useCan("title:read");
  const canSeeMovements = useCan("movement:read");
  const canReverse = useCan("movement:create");
  const canRedo = useCanAll(
    "movement:create",
    "input_purchase:create",
    "partner:read",
    "product:read",
    "category:read",
    ...(purchase.freight_id === null ? [] : ["freight:create"]),
  );
  const canEditTitle = useCan("title:update");
  const advice = useSettlementAdvice();
  const canSeeHistory = useCan("change_record:read");
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const reversed = useRef(false);
  const [reversing, setReversing] = useState(false);
  const [undoing, setUndoing] = useState<{ entryId: string; receivedOn: string } | null>(null);
  const [undoOpen, setUndoOpen] = useState(false);
  const showsDelivery = purchase.awaits_delivery === true;
  const entries = canSeeMovements && !broughtNothing(purchase) ? hasEntries(movements) : null;
  const standing = purchase.status === "registered" && !purchase.undone;
  const undoableWithoutEntry =
    INPUT_PURCHASE_UNDO_ASKS_REASON &&
    purchase.awaits_delivery === true &&
    canSeeMovements &&
    movements !== undefined &&
    purchase.version !== undefined;
  const reversible = standing && (undoableWithoutEntry || reversibleEntry(movements?.data) !== null);
  const undoReceipt: UndoReceipt = (receipt, entry) => {
    setUndoing({ entryId: entry.id, receivedOn: receipt.received_on });
    setUndoOpen(true);
  };
  const focusStatus = (event: Event) => {
    if (!reversed.current) return;
    reversed.current = false;
    event.preventDefault();
    statusHeading.current?.focus();
  };
  const supplier = purchase.supplier_name ?? REMOVED_SUPPLIER_LABEL;
  const description = [
    supplier,
    formatCalendarDate(purchase.purchased_on),
    ...(purchase.invoice_number ? [`NF ${purchase.invoice_number}`] : []),
  ].join(" · ");

  const menu: RowAction[] = [
    ...(canSeeTitles && purchase.title_id
      ? [{ kind: "link" as const, label: "Ver conta a pagar", href: titleHref(purchase.title_id, "payable") }]
      : []),
    ...(canSeeMovements
      ? [
          {
            kind: "link" as const,
            label: INPUT_PURCHASE_TEXTS.seeMovements,
            href: operationMovementsPath("input_purchase", purchase.id),
          },
        ]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("input_purchase", purchase.id) }]
      : []),
    ...(canReverse && reversible
      ? [{ kind: "destructive" as const, label: INPUT_PURCHASE_TEXTS.reverse, onSelect: () => setReversing(true) }]
      : []),
  ];

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={INPUT_PURCHASE_TEXTS.title} />
      <PageHeader
        className="pb-0"
        title={INPUT_PURCHASE_TEXTS.title}
        badges={<InputPurchaseStatusBadge status={purchase.status} />}
        description={description}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: INPUT_PURCHASE_TEXTS.list, href: OPERATION_PATHS.inputPurchases }]}
            current={`Compra de ${supplier}`}
          />
        }
        actions={<RowActions label={INPUT_PURCHASE_TEXTS.more} actions={priced ? menu : []} visibleLabel />}
      />
      {!priced ? (
        <StatusWithoutValues purchase={purchase} headingRef={statusHeading} />
      ) : movementsLoaded ? (
        <PurchaseStatus
          purchase={purchase}
          entries={entries}
          timedOut={timedOut}
          onRefresh={onRefresh}
          headingRef={statusHeading}
        />
      ) : (
        <Skeleton className="h-24" />
      )}
      {showsDelivery ? (
        <ReceiveInput
          purchase={purchase}
          onReceived={() => {
            reversed.current = true;
            onRefresh();
          }}
          onCloseAutoFocus={focusStatus}
        />
      ) : null}
      <section aria-labelledby="a-compra" className="flex flex-col gap-3">
        <h2 id="a-compra" className="text-lg font-semibold">
          {INPUT_PURCHASE_TEXTS.about}
        </h2>
        <LabeledValueList>
          <LabeledValue label="Fornecedor" value={<SupplierValue purchase={purchase} />} />
          <LabeledValue label="Data" value={<DateTime value={purchase.purchased_on} format="date" />} />
          <LabeledValue
            label="Nota"
            value={
              purchase.fiscal_note ? (
                <TextLink href={invoicePath(purchase.fiscal_note.invoice_id)}>{purchase.fiscal_note.number}</TextLink>
              ) : (
                purchase.invoice_number
              )
            }
          />
          {priced ? (
            <LabeledValue label="Categoria" value={purchase.category_name ?? REMOVED_CATEGORY_LABEL} />
          ) : null}
          {!priced || purchase.freight_value === null ? null : (
            <LabeledValue
              label="Frete"
              value={<FreightValue value={purchase.freight_value} freightId={purchase.freight_id} />}
            />
          )}
          {priced && purchase.purchase_request_id ? (
            <LabeledValue
              label={PURCHASE_REQUEST_TEXTS.label}
              value={<PurchaseRequestValue id={purchase.purchase_request_id} number={purchase.purchase_request_number} />}
            />
          ) : null}
          {priced && purchase.barter_contract_id ? (
            <LabeledValue label="Troca" value={<BarterValue contractId={purchase.barter_contract_id} />} />
          ) : null}
        </LabeledValueList>
      </section>
      <ItemsSection purchase={purchase} />
      {showsDelivery ? (
        <DeliverySection
          purchase={purchase}
          movements={movements}
          timedOut={timedOut}
          onRefresh={onRefresh}
          onUndo={INPUT_PURCHASE_UNDO_ASKS_REASON && canReverse && canSeeMovements && standing ? undoReceipt : null}
          onRestChanged={() => {
            reversed.current = true;
          }}
          onCloseAutoFocus={focusStatus}
        />
      ) : null}
      {priced ? (
        <OperationInvoices
          operation="input_purchase"
          operationId={purchase.id}
          expected={purchase.status === "canceled" ? null : purchase.fiscal_note}
        />
      ) : null}
      {priced ? (
        <section aria-labelledby="como-corrigir" className="flex flex-col gap-3">
          <h2 id="como-corrigir" className="text-lg font-semibold">
            {INPUT_PURCHASE_TEXTS.fix}
          </h2>
          {standing ? (
            <>
              <p className="max-w-prose text-sm">
                {INPUT_PURCHASE_UNDO_ASKS_REASON
                  ? INPUT_PURCHASE_TEXTS.fixRegisteredWithReason(canRedo)
                  : INPUT_PURCHASE_TEXTS.fixRegistered(canRedo)}
              </p>
              {purchase.title_has_settlements ? (
                <Alert variant="warning" role="status">
                  <TriangleAlert aria-hidden="true" />
                  <AlertDescription>{advice(INPUT_PURCHASE_TEXTS.fixSettled)}</AlertDescription>
                </Alert>
              ) : null}
              <div className="flex flex-wrap items-center gap-3">
                {canReverse && reversible ? (
                  <Button
                    type="button"
                    variant="outline"
                    className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
                    onClick={() => setReversing(true)}
                  >
                    {INPUT_PURCHASE_TEXTS.reverse}
                  </Button>
                ) : null}
                {canEditTitle && purchase.title_id ? (
                  <TextLink href={titleEditPath(purchase.title_id, "payable")}>{INPUT_PURCHASE_TEXTS.editTitle}</TextLink>
                ) : null}
              </div>
            </>
          ) : purchase.status === "reverted" ? (
            <div className="flex flex-col items-start gap-1 text-sm">
              <p>{advice(INPUT_PURCHASE_TEXTS.fixReverted)}</p>
              {canSeeTitles && purchase.title_id ? (
                <TextLink href={titleHref(purchase.title_id, "payable")}>{INPUT_PURCHASE_TEXTS.seeTitle}</TextLink>
              ) : null}
            </div>
          ) : (
            <p className="text-sm">{INPUT_PURCHASE_TEXTS.fixCanceled}</p>
          )}
        </section>
      ) : null}
      {priced && canSeeHistory ? (
        <TextLink href={historyPath("input_purchase", purchase.id)} className="self-start">
          {INPUT_PURCHASE_TEXTS.history}
        </TextLink>
      ) : null}
      <InputPurchaseReverse
        purchase={reversing ? purchase : null}
        onClose={() => setReversing(false)}
        onReversed={() => {
          reversed.current = true;
          onReversed();
        }}
        onCloseAutoFocus={focusStatus}
      />
      <ReverseMovementDialog
        open={undoOpen}
        onOpenChange={setUndoOpen}
        movementId={undoing?.entryId ?? ""}
        record="input_purchase"
        productName={null}
        receiptOn={undoing?.receivedOn ?? null}
        onReversed={() => {
          reversed.current = true;
          onReceiptReversed();
        }}
        onCloseAutoFocus={focusStatus}
      />
    </div>
  );
}

function InputPurchaseLoader({ id }: { id: string }) {
  const queryClient = useQueryClient();
  const canSeeMovements = useCan("movement:read");
  const purchaseWait = useWaitWindow(ANOTHER_MODULE_WINDOW);
  const movementWait = useWaitWindow(ANOTHER_MODULE_WINDOW);
  const [reversalAsked, setReversalAsked] = useState(false);
  const [waited, setWaited] = useState(false);
  const movementParams = operationMovementParams("input_purchase", id);
  const cachedPurchase = () => queryClient.getQueryData<InputPurchase>(inputPurchaseKeys.detail(id));
  const cachedMovements = () => queryClient.getQueryData<MovementPage>(movementKeys.list(movementParams));
  const movements = useQuery({
    ...operationMovementsQueryOptions(movementParams),
    enabled: canSeeMovements,
    refetchInterval: movementWait.refetchWhile(
      (page: MovementPage) =>
        (expectsEntries(cachedPurchase()) && !hasEntries(page)) || awaitsAnyReceipt(cachedPurchase(), page),
    ),
  });
  const purchase = useQuery({
    ...inputPurchaseQueryOptions(id),
    refetchInterval: purchaseWait.refetchWhile(
      (data: InputPurchase) =>
        data.status === "registered" &&
        (reversalAsked ||
          Boolean(data.undone) ||
          awaitsAnyReceipt(data, cachedMovements()) ||
          (expectsEntries(data) &&
            canSeeMovements &&
            cachedMovements() !== undefined &&
            !hasEntries(cachedMovements()))),
    ),
  });
  const entries = canSeeMovements ? hasEntries(movements.data) : true;
  const waiting = expectsEntries(purchase.data) && movements.isSuccess && !entries;
  if (waiting && !waited) setWaited(true);

  if (purchase.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb
            trail={[{ label: INPUT_PURCHASE_TEXTS.list, href: OPERATION_PATHS.inputPurchases }]}
            current={INPUT_PURCHASE_TEXTS.title}
          />
        </div>
        <TitleSkeleton />
        <Skeleton className="mb-8 h-24" />
        <BlocksSkeleton blocks={4} />
        <Skeleton className="mt-8 h-32" />
      </div>
    );
  }
  if (isForbidden(purchase.error)) return <ForbiddenState />;
  if (isNotFound(purchase.error)) {
    return <NotFoundState listName={INPUT_PURCHASE_TEXTS.listLower} listHref={OPERATION_PATHS.inputPurchases} />;
  }
  if (!purchase.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader
          title={INPUT_PURCHASE_TEXTS.title}
          breadcrumb={
            <PageBreadcrumb
              trail={[{ label: INPUT_PURCHASE_TEXTS.list, href: OPERATION_PATHS.inputPurchases }]}
              current={INPUT_PURCHASE_TEXTS.title}
            />
          }
        />
        <ErrorAlert message={errorMessage(purchase.error)} onRetry={() => void purchase.refetch()} />
      </div>
    );
  }

  const refresh = () => {
    purchaseWait.restart();
    movementWait.restart();
    void purchase.refetch();
    void movements.refetch();
  };

  return (
    <>
      <p role="status" className="sr-only">
        {waited && entries ? INPUT_PURCHASE_TEXTS.entriesDone : ""}
      </p>
      <InputPurchaseView
        purchase={purchase.data}
        movements={movements.data}
        movementsLoaded={!canSeeMovements || !movements.isPending}
        timedOut={movementWait.timedOut || purchaseWait.timedOut}
        onRefresh={refresh}
        onReversed={() => {
          setReversalAsked(true);
          purchaseWait.restart();
          void queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.all });
        }}
        onReceiptReversed={() => {
          purchaseWait.restart();
          movementWait.restart();
          void queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.all });
        }}
      />
    </>
  );
}

export function InputPurchasePage({ id }: { id: string }) {
  return (
    <InputPurchaseGuard>
      <InputPurchaseLoader id={id} />
    </InputPurchaseGuard>
  );
}
