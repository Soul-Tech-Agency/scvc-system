"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Info, Trash2, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState, type ReactNode, type RefObject } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Document, EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { NotAvailableState } from "@/components/shared/not-available-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { StatusBadge } from "@/components/shared/status-badge";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate, formatDateTime, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { todayInBrasilia } from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";

import type { AdvanceOpenTitle, ContractAdvance, ContractAdvanceMove } from "../api/contract-advances";
import { useContractLinks, type ContractLink } from "../api/contract-links";
import {
  RemovedContractError,
  useContract,
  useTolerateContract,
  type Barter,
  type BarterPurchase,
  type Contract,
} from "../api/contracts";
import { useContractFixations, type Fixation } from "../api/fixations";
import { contractKeys } from "../api/keys";
import { LATEST_DELIVERIES, usePurchases } from "../api/purchases";
import { useSales } from "../api/sales";
import { fixationToDeduct } from "../lib/advance-offers";
import { CONTRACT_ADVANCES_OFFERED } from "../lib/contract-advances";
import { REMOVED_CONTRACT_TEXTS, removedWhen } from "../lib/contract-removal";
import {
  CONTRACT_KIND_TEXTS,
  NO_NUMBER_TEXT,
  contractBarterSentence,
  contractShortName,
  contractTitle,
  kindOfContract,
  otherKind,
  toDeliverOf,
} from "../lib/contracts";
import { unpricedText } from "../lib/commercial";
import {
  BASIS_TEXTS,
  BY_VALUE_TEXTS,
  LOAD_PRICE_TEXTS,
  deliveredValueText,
  overValueText,
  valueProgress,
  type ValueProgress,
} from "../lib/contracts-by-value";
import { REMOVED_PARTNER_LABEL, REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { brasiliaParts } from "../lib/moment";
import { takesNothingMore } from "../lib/no-longer-owed";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  COMMERCIAL_PATHS,
  contractCommissionsPath,
  contractDeliveriesPath,
  contractEditPath,
  contractPurchasePath,
  harvestPath,
  historyPath,
  inputPurchasePath,
  partnerPath,
  productPath,
  titleHref,
} from "../lib/paths";
import { useCanDeductAdvance } from "../lib/use-can-deduct-advance";
import { BlocksSkeleton, TitleSkeleton } from "./detail-parts";
import { PrintContractButton } from "./print-contract-button";
import { BrokerDueDateDialog } from "./broker-due-date-dialog";
import { RegisterAdvanceDialog, ReverseAdvanceDialog } from "./contract-advance-dialogs";
import { ContractAdvancesSection } from "./contract-advances-section";
import { BrokerageSection } from "./contract-brokerage-section";
import {
  CloseContractDialog,
  REOPEN_TEXTS,
  RemoveContractDialog,
  RemoveFixationDialog,
  RemoveLinkDialog,
  ReopenContractDialog,
} from "./contract-dialogs";
import { BUYERS_DIALOG_TEXTS, ContractBuyersDialog } from "./contract-buyers-dialog";
import { BUYERS_TEXTS, rootDiffers } from "./contract-buyers-editor";
import { ContractNumberDialog } from "./contract-number-dialog";
import { ContractToleranceDialog, TOLERANCE_PERCENT_TEXTS } from "./contract-tolerance-dialog";
import { QualityItemsList } from "./quality-items-list";
import { ContractLinkDialog } from "./contract-link-dialog";
import { ProgressBar, SackAbbr, invoiceText, partOfText, sacks } from "./contract-parts";
import { DeliveriesSection, LinksSection, SaleFixationsSection, SectionHeading, linkPartner } from "./contract-sections";
import { DeductAdvanceDialog, UndoDeductionDialog, type DeductionToUndo } from "./deduct-advance-dialog";
import {
  BarterProgressBadge,
  ContractKindBadge,
  ContractStatusBadge,
  OverContractBadge,
  ToBeFixedBadge,
} from "./finance-badges";
import { FixationDialog } from "./fixation-dialog";
import { LinkAdvanceDialog } from "./link-advance-dialog";
import { NoLongerOwedLine } from "./no-longer-owed-line";
import { RestoreContractDialog } from "./restore-contract-dialog";
import { ReturnAdvanceDialog, ReverseReturnDialog } from "./return-advance-dialogs";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";
import { isSigned } from "../api/contract-attachments-contract";
import { SignedBadgeLink } from "./signed-badge";
import { SignedCopiesSection } from "./signed-copies-section";
import { SplitTicketDialog } from "./split-ticket-dialog";

export const CONTRACT_PAGE_TEXTS = {
  list: "Contratos",
  listLower: "contratos",
  about: "O contrato",
  progress: "Andamento",
  edit: "Editar",
  more: "Mais ações",
  history: "Ver o histórico deste contrato",
  deliveryOver: "O prazo de entrega passou.",
  number: "Número",
  changeNumber: "Mudar o número",
  giveNumber: "Dar um número",
  paperNumber: "Digite o número que ele tem no papel.",
  quality: "Padrão de classificação",
  noQuality: "Este contrato não tem padrão de classificação.",
  defineItems: "Definir os itens",
  changeItems: "Mudar os itens",
  commissions: "Ver as comissões deste contrato",
  charge: "Cobrança da diferença",
  seeCharge: "Ver a conta a receber",
  barter: "Troca por insumos",
  barterPurchases: "Compras de insumos da troca",
  barterExplained:
    "Cada entrega deste contrato compensa a conta a receber dela com a conta a pagar destes insumos, sem movimentar conta.",
  askToRestore: "Para trazer de volta, peça ao dono.",
};

const TRAIL = [{ label: CONTRACT_PAGE_TEXTS.list, href: COMMERCIAL_PATHS.contracts }] as const;

const NAME_WRAP = "min-w-0 wrap-anywhere";

function NamedLink({ name, href, canOpen }: { name: string | null; href: string; canOpen: boolean }) {
  if (name === null) return null;
  return canOpen ? (
    <TextLink href={href} className={NAME_WRAP}>
      {name}
    </TextLink>
  ) : (
    <span className={NAME_WRAP}>{name}</span>
  );
}

function dueWordOf(contract: Contract): string {
  const kind = kindOfContract(contract.kind);
  if (kind === "sale" && contract.pricing === "to_be_fixed") return "fixação";
  return CONTRACT_KIND_TEXTS[kind].word;
}

const TOLERANCE_TEXTS = {
  tolerate: "Tolerar diferença",
  undo: "Voltar a avisar",
  tolerated: "Diferença tolerada.",
  undone: "O aviso da diferença voltou.",
};

function Notices({ contract, today, onUndo }: { contract: Contract; today: string; onUndo: (() => void) | null }) {
  const notices: ReactNode[] = [];
  if (contract.within_tolerance) {
    notices.push(
      <Alert key="within" variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>
          {`A falta está dentro da tolerância de ${contract.tolerance_percent?.replace(".", ",")}% do contrato. Os números não mudam.`}
        </AlertDescription>
      </Alert>,
    );
  }
  if (contract.tolerated) {
    notices.push(
      <Alert key="tolerated" variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>
          {`Diferença tolerada por ${contract.tolerated.by.name ?? "um usuário removido"} em ${formatDateTime(contract.tolerated.at)}. Os números não mudam.`}
          {onUndo ? (
            <Button type="button" variant="outline" className="mt-2 flex" onClick={onUndo}>
              {TOLERANCE_TEXTS.undo}
            </Button>
          ) : null}
        </AlertDescription>
      </Alert>,
    );
  }
  if (contract.status === "closed" && contract.closed_at) {
    notices.push(
      <Alert key="closed" variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>
          {`Este contrato foi encerrado em ${formatCalendarDate(brasiliaParts(contract.closed_at).date)}. Ele não recebe mais entregas, fixações nem ligações. O que foi feito continua aqui.`}
        </AlertDescription>
      </Alert>,
    );
  }
  if (
    contract.status === "open" &&
    contract.payment_modality === "term" &&
    contract.payment_due_on !== null &&
    contract.payment_due_on < today
  ) {
    notices.push(
      <Alert key="due" variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>
          {`A data de vencimento do contrato (${formatCalendarDate(contract.payment_due_on)}) já passou. As próximas contas vencem no dia de cada ${dueWordOf(contract)}.`}
        </AlertDescription>
      </Alert>,
    );
  }
  const beyond =
    contract.quantity === null ? 0 : Math.max(contract.delivered, contract.fixed) - contract.quantity;
  if (beyond > 0) {
    notices.push(
      <Alert key="beyond" variant="warning" role="status">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription>{`As entregas passam do que o contrato prevê em ${sacks(beyond)}.`}</AlertDescription>
      </Alert>,
    );
  }
  return notices.length > 0 ? <div className="flex flex-col gap-3">{notices}</div> : null;
}

function ContractPriceValue({ contract }: { contract: Contract }) {
  if (contract.pricing === "fixed") return <Money value={contract.price_per_sack} per="sc" />;
  return (
    <span className="flex flex-wrap items-center gap-2">
      <ToBeFixedBadge />
      {kindOfContract(contract.kind) === "purchase" ? (
        <span>{`Última lousa lançada mais ${formatMoney(contract.premium ?? 0)} / sc`}</span>
      ) : null}
    </span>
  );
}

function loadPriceLine(contract: Contract): string {
  if (contract.pricing === "fixed") {
    return `${LOAD_PRICE_TEXTS.fixed.label}: ${formatMoney(contract.price_per_sack)} por saca`;
  }
  return contract.premium
    ? `${BY_VALUE_TEXTS.boardPrice} + ${formatMoney(contract.premium)} por saca`
    : BY_VALUE_TEXTS.boardPrice;
}

function NumberValue({ contract, onChange }: { contract: Contract; onChange?: () => void }) {
  const canUpdate = useCan("contract:update") && onChange !== undefined;
  if (contract.number) {
    return (
      <span className="inline-flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="tabular-nums">{contract.number}</span>
        {canUpdate ? (
          <Button type="button" variant="link" className="h-auto px-0" onClick={onChange}>
            {CONTRACT_PAGE_TEXTS.changeNumber}
          </Button>
        ) : null}
      </span>
    );
  }
  return (
    <span className="flex flex-col items-start gap-1">
      <span className="inline-flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="text-muted-foreground">{NO_NUMBER_TEXT}</span>
        {canUpdate ? (
          <Button type="button" variant="link" className="h-auto px-0" onClick={onChange}>
            {CONTRACT_PAGE_TEXTS.giveNumber}
          </Button>
        ) : null}
      </span>
      {canUpdate ? <span className="text-sm text-muted-foreground">{CONTRACT_PAGE_TEXTS.paperNumber}</span> : null}
    </span>
  );
}

function QualitySection({ contract }: { contract: Contract }) {
  const canUpdate = useCan("contract:update");
  const editable = canUpdate && contract.status === "open" && !contract.deleted_at;
  const empty = contract.quality_items.length === 0;
  return (
    <section aria-labelledby="padrao-de-classificacao" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SectionHeading id="padrao-de-classificacao">{CONTRACT_PAGE_TEXTS.quality}</SectionHeading>
        {editable ? (
          <TextLink href={contractEditPath(contract.id)}>
            {empty ? CONTRACT_PAGE_TEXTS.defineItems : CONTRACT_PAGE_TEXTS.changeItems}
          </TextLink>
        ) : null}
      </div>
      <QualityItemsList
        items={contract.quality_items}
        emptyText={CONTRACT_PAGE_TEXTS.noQuality}
        label={CONTRACT_PAGE_TEXTS.quality}
      />
    </section>
  );
}

function AboutSection({
  contract,
  today,
  onNumber,
  onBuyers,
  buyersButton,
}: {
  contract: Contract;
  today: string;
  onNumber?: () => void;
  onBuyers?: () => void;
  buyersButton?: RefObject<HTMLButtonElement | null>;
}) {
  const kind = kindOfContract(contract.kind);
  const canPartner = useCan("partner:read");
  const canProduct = useCan("product:read");
  const canHarvest = useCan("harvest:read");
  const canUpdate = useCan("contract:update");
  const buyers = contract.buyers ?? [];
  const principal = buyers.find((buyer) => buyer.principal);
  const others = buyers.filter((buyer) => !buyer.principal);
  const canChangeBuyers =
    onBuyers !== undefined && canUpdate && kind === "sale" && contract.pricing === "fixed" && !contract.barter;
  const over = contract.status === "open" && !contract.deleted_at && contract.delivery_until < today;
  return (
    <section aria-labelledby="o-contrato" className="flex flex-col gap-3">
      <SectionHeading id="o-contrato">{CONTRACT_PAGE_TEXTS.about}</SectionHeading>
      <LabeledValueList>
        <LabeledValue label={CONTRACT_PAGE_TEXTS.number} value={<NumberValue contract={contract} onChange={onNumber} />} />
        <LabeledValue
          label={CONTRACT_KIND_TEXTS[kind].partner}
          value={
            contract.partner_name === null ? (
              REMOVED_PARTNER_LABEL
            ) : (
              <span className="flex flex-wrap items-center gap-x-4 gap-y-1">
                <NamedLink name={contract.partner_name} href={partnerPath(contract.partner_id)} canOpen={canPartner} />
                {canChangeBuyers ? (
                  <Button ref={buyersButton} type="button" variant="ghost" onClick={onBuyers}>
                    {BUYERS_DIALOG_TEXTS.change}
                  </Button>
                ) : null}
              </span>
            )
          }
        />
        {others.length > 0 ? (
          <LabeledValue
            label="Outros compradores"
            value={
              <ul className="flex flex-col gap-2">
                {others.map((buyer) => (
                  <li key={buyer.partner_id} className="flex flex-col gap-0.5">
                    <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
                      {buyer.name === null ? (
                        REMOVED_PARTNER_LABEL
                      ) : (
                        <NamedLink name={buyer.name} href={partnerPath(buyer.partner_id)} canOpen={canPartner} />
                      )}
                      <Document value={buyer.document} />
                    </span>
                    {rootDiffers(principal?.document, buyer.document) ? (
                      <span className="text-sm text-muted-foreground">{BUYERS_TEXTS.rootDiffers}</span>
                    ) : null}
                  </li>
                ))}
              </ul>
            }
          />
        ) : null}
        <LabeledValue
          label="Produto"
          value={
            contract.product_name === null ? (
              REMOVED_PRODUCT_LABEL
            ) : (
              <NamedLink name={contract.product_name} href={productPath(contract.product_id)} canOpen={canProduct} />
            )
          }
        />
        <LabeledValue
          label="Safra"
          value={<NamedLink name={contract.harvest_name} href={harvestPath(contract.harvest_id)} canOpen={canHarvest} />}
        />
        {contract.agreed_value != null ? (
          <>
            <LabeledValue label={BY_VALUE_TEXTS.basis} value={BASIS_TEXTS.value} />
            <LabeledValue label={BY_VALUE_TEXTS.value} value={<Money value={contract.agreed_value} />} />
            <LabeledValue
              label={BY_VALUE_TEXTS.loadPrice}
              value={<span className="tabular-nums">{loadPriceLine(contract)}</span>}
            />
          </>
        ) : (
          <>
            <LabeledValue
              label="Quantidade"
              value={<Quantity value={contract.quantity} unit="sc" also="kg" layout="inline" />}
            />
            <LabeledValue label="Preço" value={<ContractPriceValue contract={contract} />} />
          </>
        )}
        <LabeledValue label="Pagamento" value={contractBarterSentence(contract)} />
        <LabeledValue
          label="Entrega"
          value={
            <span className="flex flex-col">
              <span className="tabular-nums">
                {`${formatCalendarDate(contract.delivery_from)} a ${formatCalendarDate(contract.delivery_until)}`}
              </span>
              {over ? <span className="text-sm text-muted-foreground">{CONTRACT_PAGE_TEXTS.deliveryOver}</span> : null}
            </span>
          }
        />
        {contract.shortfall ? (
          <LabeledValue
            label={CONTRACT_PAGE_TEXTS.charge}
            value={
              <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <Money value={contract.shortfall.amount} />
                {contract.shortfall.title_id ? (
                  <TextLink href={titleHref(contract.shortfall.title_id, "receivable")}>
                    {CONTRACT_PAGE_TEXTS.seeCharge}
                  </TextLink>
                ) : null}
              </span>
            }
          />
        ) : null}
        <LabeledValue
          label="Observações"
          value={contract.notes ? <span className="whitespace-pre-line wrap-anywhere">{contract.notes}</span> : null}
        />
      </LabeledValueList>
    </section>
  );
}

function OpenAmount({ purchase }: { purchase: BarterPurchase }) {
  const value = purchase.payable_open_amount;
  if (takesNothingMore(purchase)) {
    return (
      <span className="flex flex-col sm:ml-auto sm:max-w-64 sm:items-end">
        <span>Nada em aberto</span>
        <NoLongerOwedLine bill={purchase} className="whitespace-normal" />
      </span>
    );
  }
  return value > 0 ? <Money value={value} /> : <StatusBadge variant="success" icon={CircleCheck} label="Quitada" />;
}

function BarterSection({ contract, barter }: { contract: Contract; barter: Barter }) {
  const canReadPurchases = useCan("input_purchase:read");
  const isDesktop = useMediaQuery("(min-width: 640px)", true);
  const cash = contract.quantity === null ? null : contract.quantity - barter.quantity;
  const offset = barter.quantity - barter.remaining_quantity;
  const date = (purchase: BarterPurchase) => {
    const text = formatCalendarDate(purchase.purchased_on);
    return canReadPurchases ? <TextLink href={inputPurchasePath(purchase.id)}>{text}</TextLink> : text;
  };
  return (
    <section aria-labelledby="troca-por-insumos" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SectionHeading id="troca-por-insumos">{CONTRACT_PAGE_TEXTS.barter}</SectionHeading>
        <BarterProgressBadge remaining={barter.remaining_quantity} />
      </div>
      <LabeledValueList>
        <LabeledValue
          label="Troca"
          value={
            <span className="tabular-nums">
              {sacks(barter.quantity)} (<Money value={barter.value} />)
            </span>
          }
        />
        <LabeledValue label="Em dinheiro" value={cash === null || cash > 0 ? sacks(cash) : "Nenhuma"} />
        <LabeledValue
          label="Compensado"
          value={
            <span className="flex flex-col gap-1">
              <span className="tabular-nums">
                {partOfText(offset, barter.quantity)} (<Money value={barter.offset_value} />)
              </span>
              <ProgressBar value={offset} max={barter.quantity} className="max-w-60" />
            </span>
          }
        />
        {barter.remaining_quantity > 0 ? (
          <LabeledValue
            label="Falta compensar"
            value={
              <span className="tabular-nums">
                {sacks(barter.remaining_quantity)} (<Money value={barter.remaining_value} />)
              </span>
            }
          />
        ) : null}
      </LabeledValueList>
      {isDesktop ? (
        <div className="surface">
          <Table>
            <caption className="sr-only">{CONTRACT_PAGE_TEXTS.barterPurchases}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3 text-right">
                  Data
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  Nota
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Valor
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right">
                  Em aberto na conta a pagar
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {barter.input_purchases.map((purchase: BarterPurchase) => (
                <TableRow key={purchase.id} className="h-10 hover:bg-transparent">
                  <TableCell className="px-3 text-right tabular-nums">{date(purchase)}</TableCell>
                  <TableCell className="px-3">{invoiceText(purchase.invoice_number)}</TableCell>
                  <TableCell className="px-3 text-right">
                    <Money value={purchase.total} />
                  </TableCell>
                  <TableCell className="px-3 text-right">
                    <OpenAmount purchase={purchase} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label={CONTRACT_PAGE_TEXTS.barterPurchases} className="flex flex-col gap-3">
          {barter.input_purchases.map((purchase: BarterPurchase) => (
            <li key={purchase.id} className="flex flex-col gap-1 surface p-3 text-sm">
              <span className="font-medium tabular-nums">
                {date(purchase)} · {invoiceText(purchase.invoice_number)}
              </span>
              <span>
                Valor <Money value={purchase.total} />
              </span>
              <span className="flex flex-wrap items-center gap-1">
                {takesNothingMore(purchase) ? null : "Em aberto "}
                <OpenAmount purchase={purchase} />
              </span>
            </li>
          ))}
        </ul>
      )}
      <p className="text-sm text-muted-foreground">{CONTRACT_PAGE_TEXTS.barterExplained}</p>
    </section>
  );
}

const PROGRESS_ROW = "flex flex-col gap-1 sm:grid sm:grid-cols-[10rem_minmax(0,1fr)_8rem] sm:items-center sm:gap-4";

function ProgressLine({ label, value, of }: { label: string; value: number | null; of: number | null }) {
  return (
    <div className={PROGRESS_ROW}>
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="tabular-nums">{value === null ? <EmptyValue /> : partOfText(value, of)}</dd>
      {value === null || of === null ? null : (
        <dd aria-hidden="true">
          <ProgressBar value={value} max={of} />
        </dd>
      )}
    </div>
  );
}

function ValueProgressSection({
  progress,
  open,
  tolerated,
}: {
  progress: ValueProgress;
  open: boolean;
  tolerated: boolean;
}) {
  return (
    <section aria-labelledby="andamento" className="flex flex-col gap-3">
      <SectionHeading id="andamento">{CONTRACT_PAGE_TEXTS.progress}</SectionHeading>
      <dl className="flex flex-col gap-3">
        <div className={PROGRESS_ROW}>
          <dt className="text-sm text-muted-foreground">{BY_VALUE_TEXTS.delivered}</dt>
          <dd className="tabular-nums">
            <SackAbbr text={`${formatMoney(progress.delivered)} (${sacks(progress.pricedGrams)})`} />
          </dd>
          <dd>
            <ProgressBar
              value={progress.delivered}
              max={progress.agreed}
              label={`${BY_VALUE_TEXTS.delivered} ${deliveredValueText(progress)}`}
            />
          </dd>
        </div>
        {open && progress.over === 0 ? (
          <div className={PROGRESS_ROW}>
            <dt className="text-sm text-muted-foreground">{BY_VALUE_TEXTS.left}</dt>
            <dd>
              <Money value={progress.missing} />
            </dd>
          </div>
        ) : null}
      </dl>
      {progress.over > 0 ? <OverContractBadge label={overValueText(progress.over)} /> : null}
      {progress.unpricedGrams > 0 ? (
        <p className="flex flex-col text-sm tabular-nums">
          <span>{unpricedText(progress.unpricedGrams)}</span>
          <span className="text-muted-foreground">{BY_VALUE_TEXTS.countsWhenPriced}</span>
        </p>
      ) : null}
      {!open && !tolerated && progress.missing > 0 ? (
        <p className="text-sm font-medium tabular-nums">{`Faltaram ${formatMoney(progress.missing)}`}</p>
      ) : null}
    </section>
  );
}

function ProgressSection({ contract }: { contract: Contract }) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const kind = kindOfContract(contract.kind);
  const texts = CONTRACT_KIND_TEXTS[kind];
  const toBeFixed = contract.pricing === "to_be_fixed";
  return (
    <section aria-labelledby="andamento" className="flex flex-col gap-3">
      <SectionHeading id="andamento">{CONTRACT_PAGE_TEXTS.progress}</SectionHeading>
      <dl className="flex flex-col gap-3">
        <ProgressLine label="Entregue" value={contract.delivered} of={contract.quantity} />
        <ProgressLine
          label="Falta entregar"
          value={toDeliverOf(contract)}
          of={contract.quantity}
        />
        {toBeFixed ? (
          <ProgressLine
            label={kind === "sale" ? "Fixado" : "Fixado e entregue"}
            value={contract.fixed}
            of={contract.quantity}
          />
        ) : null}
        {kind === "sale" && toBeFixed && contract.unpriced_delivered !== null ? (
          <ProgressLine label="Entregue sem preço" value={contract.unpriced_delivered} of={null} />
        ) : null}
        {isFarm ? null : (
          <>
            <ProgressLine label={texts.covered} value={contract.covered} of={contract.quantity} />
            <ProgressLine label={texts.uncovered} value={contract.uncovered} of={contract.quantity} />
          </>
        )}
      </dl>
    </section>
  );
}

type Opened =
  | { kind: "fix" }
  | { kind: "link"; link: ContractLink | null }
  | { kind: "close" }
  | { kind: "reopen" }
  | { kind: "remove" }
  | { kind: "remove-fixation"; fixation: Fixation }
  | { kind: "remove-link"; link: ContractLink }
  | { kind: "number" }
  | { kind: "tolerance" }
  | { kind: "buyers" }
  | { kind: "broker-date" }
  | { kind: "split-ticket" }
  | { kind: "advance" }
  | { kind: "link-advance" }
  | { kind: "reverse-advance"; advance: ContractAdvance }
  | { kind: "deduct"; titleId: string; bills: readonly AdvanceOpenTitle[]; byItself?: boolean }
  | { kind: "undo-deduction"; deduction: DeductionToUndo }
  | { kind: "return-advance" }
  | { kind: "reverse-return"; move: ContractAdvanceMove };

function ContractView({ contract, query }: { contract: Contract; query: ReturnType<typeof useContract> }) {
  const router = useRouter();
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const [today] = useState(() => todayInBrasilia());
  const kind = kindOfContract(contract.kind);
  const otherWord = CONTRACT_KIND_TEXTS[otherKind(kind)].word;
  const open = contract.status === "open";
  const progress = valueProgress(contract);
  const byValue = progress !== null;
  const toBeFixed = contract.pricing === "to_be_fixed" && !byValue;
  const saleToBeFixed = kind === "sale" && toBeFixed;
  const isOwner = useIsOwner();
  const can = {
    fix: useCan("fixation:create"),
    removeFixation: useCan("fixation:delete"),
    readFixations: useCan("fixation:read"),
    buy: useCan("purchase:create"),
    readPurchases: useCan("purchase:read"),
    readSales: useCan("sale:read"),
    updateSale: useCan("sale:update"),
    link: useCan("contract_link:create") && !isFarm && !byValue,
    updateLink: useCan("contract_link:update"),
    removeLink: useCan("contract_link:delete"),
    readLinks: useCan("contract_link:read"),
    update: useCan("contract:update"),
    remove: useCan("contract:delete"),
    history: useCan("change_record:read"),
    commissions: useCan("commission:read"),
    pay: useCan("settlement:create"),
    readAccounts: useCan("account:read"),
    readTransactions: useCan("transaction:read"),
    reverse: useCan("settlement:delete"),
    deduct: useCanDeductAdvance(),
  };
  const queryClient = useQueryClient();
  const tolerance = useTolerateContract();
  const setTolerated = async (tolerated: boolean) => {
    if (tolerance.isPending) return;
    try {
      await tolerance.mutateAsync({ id: contract.id, tolerated });
      notify.success(tolerated ? TOLERANCE_TEXTS.tolerated : TOLERANCE_TEXTS.undone);
      if (!tolerated) focusPageHeading();
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };
  const short = contract.delivered > 0 && ((contract.missing ?? 0) > 0 || (contract.missing_value ?? 0) > 0);
  const fixations = useContractFixations(contract.id, { enabled: saleToBeFixed && can.readFixations });
  const links = useContractLinks(contract, { enabled: can.readLinks && !isFarm && !byValue });
  const purchases = usePurchases(
    { contract_id: contract.id, per_page: LATEST_DELIVERIES },
    { enabled: kind === "purchase" && can.readPurchases },
  );
  const sales = useSales({ contract_id: contract.id, per_page: LATEST_DELIVERIES }, { enabled: kind === "sale" && can.readSales });
  const [opened, setOpened] = useState<Opened | null>(null);
  const [visible, setVisible] = useState(false);
  const fixationsHeading = useRef<HTMLHeadingElement>(null);
  const linksHeading = useRef<HTMLHeadingElement>(null);
  const copiesHeading = useRef<HTMLHeadingElement>(null);
  const advancesHeading = useRef<HTMLHeadingElement>(null);
  const buyersButton = useRef<HTMLButtonElement>(null);
  const focusAfter = useRef<"page" | "fixations" | "links" | "advances" | null>(null);
  const title = contractTitle(contract);
  const partner = contract.partner_name ?? REMOVED_PARTNER_LABEL;

  const show = (next: Opened) => {
    focusAfter.current = null;
    setOpened(next);
    setVisible(true);
  };

  const linkLabel = `Ligar a contrato de ${otherWord}`;
  let primary: ReactNode = null;
  let linkIsPrimary = false;
  if (open && saleToBeFixed) {
    if (can.fix) {
      primary = (
        <Button type="button" className="max-sm:w-full" onClick={() => show({ kind: "fix" })}>
          Registrar fixação
        </Button>
      );
    }
  } else if (open && kind === "purchase") {
    if (can.buy) {
      primary = (
        <Button asChild className="max-sm:w-full">
          <Link href={contractPurchasePath(contract.id)}>{toBeFixed ? "Registrar fixação" : "Registrar compra"}</Link>
        </Button>
      );
    }
  } else if (open && can.link) {
    linkIsPrimary = true;
    primary = (
      <Button type="button" className="max-sm:w-full" onClick={() => show({ kind: "link", link: null })}>
        {linkLabel}
      </Button>
    );
  }

  const canReadDeliveries = kind === "purchase" ? can.readPurchases : can.readSales;
  const menu: RowAction[] = [
    ...(open && can.link && !linkIsPrimary
      ? [{ kind: "select" as const, label: linkLabel, onSelect: () => show({ kind: "link", link: null }) }]
      : []),
    ...(open && can.update
      ? [{ kind: "select" as const, label: "Encerrar contrato", onSelect: () => show({ kind: "close" }) }]
      : []),
    ...(isOwner && contract.closed_at
      ? [{ kind: "select" as const, label: REOPEN_TEXTS.menu, onSelect: () => show({ kind: "reopen" }) }]
      : []),
    ...(can.update && short && !contract.tolerated && !contract.within_tolerance
      ? [{ kind: "select" as const, label: TOLERANCE_TEXTS.tolerate, onSelect: () => void setTolerated(true) }]
      : []),
    ...(can.update
      ? [{ kind: "select" as const, label: TOLERANCE_PERCENT_TEXTS.title, onSelect: () => show({ kind: "tolerance" }) }]
      : []),
    ...(canReadDeliveries
      ? [
          {
            kind: "link" as const,
            label: `Ver as ${CONTRACT_KIND_TEXTS[kind].operations} deste contrato`,
            href: contractDeliveriesPath(kind, contract.id),
          },
        ]
      : []),
    ...(contract.brokerage && can.commissions
      ? [{ kind: "link" as const, label: CONTRACT_PAGE_TEXTS.commissions, href: contractCommissionsPath(contract.id) }]
      : []),
    ...(can.history ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("contract", contract.id) }] : []),
    ...(can.remove
      ? [
          {
            kind: "destructive" as const,
            label: "Remover",
            onSelect: () => show({ kind: "remove" }),
          },
        ]
      : []),
  ];

  const changeVisible = (next: boolean) => setVisible(next);
  const closeAutoFocus = (event: Event) => {
    const target = focusAfter.current;
    if (!target) return;
    focusAfter.current = null;
    event.preventDefault();
    if (target === "fixations") fixationsHeading.current?.focus();
    else if (target === "links") linksHeading.current?.focus();
    else if (target === "advances") advancesHeading.current?.focus();
    else focusPageHeading();
  };
  const refreshAll = () => {
    setVisible(false);
    void fixations.refetch();
    void links.refetch();
  };
  const leave = () => router.push(COMMERCIAL_PATHS.contracts);
  const goToCopies = () => {
    copiesHeading.current?.scrollIntoView({ block: "start" });
    copiesHeading.current?.focus();
  };
  const refreshContract = () => void queryClient.invalidateQueries({ queryKey: contractKeys.detail(contract.id) });

  const showBills = CONTRACT_ADVANCES_OFFERED && (contract.advances?.advanced ?? 0) > 0;
  const onDeduct = can.deduct ? (titleId: string) => show({ kind: "deduct", titleId, bills: [] }) : null;
  const fixationsSection = saleToBeFixed ? (
    <SaleFixationsSection
      state={{
        rows: fixations.data?.data,
        isPending: fixations.isPending,
        error: fixations.error,
        onRetry: () => void fixations.refetch(),
      }}
      canRead={can.readFixations}
      canRegister={open && can.fix}
      canRemove={can.removeFixation}
      showBills={showBills}
      headingRef={fixationsHeading}
      onRegister={() => show({ kind: "fix" })}
      onRemove={(fixation) => show({ kind: "remove-fixation", fixation })}
      onDeduct={onDeduct}
    />
  ) : null;
  const deliveriesSection = (
    <DeliveriesSection
      contract={contract}
      purchases={{
        rows: purchases.data?.data,
        total: purchases.data?.meta.total,
        isPending: purchases.isPending,
        error: purchases.error,
        onRetry: () => void purchases.refetch(),
      }}
      sales={{
        rows: sales.data?.data,
        total: sales.data?.meta.total,
        isPending: sales.isPending,
        error: sales.error,
        onRetry: () => void sales.refetch(),
      }}
      canRead={canReadDeliveries}
      canRegister={open && kind === "purchase" && can.buy}
      showBills={showBills && !saleToBeFixed}
      onDeduct={onDeduct}
      onSplitTicket={
        open && kind === "sale" && contract.agreed_value == null && can.readSales && can.updateSale
          ? () => show({ kind: "split-ticket" })
          : undefined
      }
    />
  );
  const removingLink = opened?.kind === "remove-link" ? opened.link : null;
  const hasAdvances = (contract.advances?.items.length ?? 0) > 0;
  const billsToDeduct = contract.advances?.open_titles ?? [];
  const advancesSection =
    contract.advances && (hasAdvances || CONTRACT_ADVANCES_OFFERED) ? (
      <ContractAdvancesSection
        contract={contract}
        advances={contract.advances}
        refreshing={query.isFetching}
        failed={query.isRefetchError && !query.isFetching}
        headingRef={advancesHeading}
        onRetry={() => {
          advancesHeading.current?.focus();
          void query.refetch();
        }}
        onRegister={
          CONTRACT_ADVANCES_OFFERED && open && can.pay && can.readAccounts ? () => show({ kind: "advance" }) : null
        }
        onLink={
          CONTRACT_ADVANCES_OFFERED && open && can.pay && can.readTransactions
            ? () => show({ kind: "link-advance" })
            : null
        }
        onDeduct={
          can.deduct && contract.advances.balance > 0 && billsToDeduct.length > 0
            ? () => show({ kind: "deduct", titleId: billsToDeduct[0].title_id, bills: billsToDeduct })
            : null
        }
        onReturn={
          CONTRACT_ADVANCES_OFFERED && can.pay && can.readAccounts && contract.advances.balance > 0
            ? () => show({ kind: "return-advance" })
            : null
        }
        onReverse={can.reverse ? (advance) => show({ kind: "reverse-advance", advance }) : null}
        onUndoDeduction={can.reverse ? (deduction) => show({ kind: "undo-deduction", deduction }) : null}
        onReverseReturn={can.reverse ? (move) => show({ kind: "reverse-return", move }) : null}
      />
    ) : null;

  return (
    <div className="mx-auto flex w-full max-w-3xl min-w-0 flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        className="pb-0"
        title={title}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={partner} />}
        badges={
          <>
            <ContractKindBadge kind={contract.kind} />
            <ContractStatusBadge status={contract.status} />
            <SignedBadgeLink signed={isSigned(contract)} onGo={goToCopies} />
          </>
        }
        description={
          <span className="wrap-anywhere">
            <SackAbbr
              text={[
                contract.product_name,
                contract.harvest_name,
                progress ? formatMoney(progress.agreed) : sacks(contract.quantity),
              ]
                .filter(Boolean)
                .join(" · ")}
            />
          </span>
        }
        actions={
          <div className="flex flex-wrap gap-2 max-sm:w-full">
            {primary}
            {open && can.update ? (
              <Button asChild variant="outline">
                <Link href={contractEditPath(contract.id)}>{CONTRACT_PAGE_TEXTS.edit}</Link>
              </Button>
            ) : null}
            <PrintContractButton contractId={contract.id} contractKind={kind} contractName={contractShortName(contract)} />
            <RowActions label={CONTRACT_PAGE_TEXTS.more} actions={menu} visibleLabel />
          </div>
        }
      />
      <Notices contract={contract} today={today} onUndo={can.update ? () => void setTolerated(false) : null} />
      {hasAdvances ? advancesSection : null}
      <AboutSection contract={contract} today={today} onNumber={() => show({ kind: "number" })} onBuyers={() => show({ kind: "buyers" })} buyersButton={buyersButton} />
      {contract.barter ? <BarterSection contract={contract} barter={contract.barter} /> : null}
      <SignedCopiesSection contract={contract} headingRef={copiesHeading} />
      {kind === "sale" ? <QualitySection contract={contract} /> : null}
      {progress ? <ValueProgressSection progress={progress} open={open} tolerated={Boolean(contract.tolerated || contract.within_tolerance)} /> : <ProgressSection contract={contract} />}
      {hasAdvances ? null : advancesSection}
      {contract.brokerage ? (
        <BrokerageSection
          contract={contract}
          brokerage={contract.brokerage}
          onSetDate={() => show({ kind: "broker-date" })}
        />
      ) : null}
      {fixationsSection}
      {deliveriesSection}
      {isFarm || byValue ? null : (
        <LinksSection
          contract={contract}
          state={{
            rows: links.data?.data,
            isPending: links.isPending,
            error: links.error,
            onRetry: () => void links.refetch(),
          }}
          canRead={can.readLinks}
          canCreate={open && can.link}
          canUpdate={open && can.updateLink}
          canRemove={open && can.removeLink}
          headingRef={linksHeading}
          onCreate={() => show({ kind: "link", link: null })}
          onEdit={(link) => show({ kind: "link", link })}
          onRemove={(link) => show({ kind: "remove-link", link })}
        />
      )}
      {can.history ? (
        <TextLink href={historyPath("contract", contract.id)} className="self-start">
          {CONTRACT_PAGE_TEXTS.history}
        </TextLink>
      ) : null}
      <FixationDialog
        open={visible && opened?.kind === "fix"}
        onOpenChange={changeVisible}
        contract={opened?.kind === "fix" ? contract : null}
        onRegistered={(fixation) => {
          const titleId = can.deduct ? fixationToDeduct(fixation) : null;
          if (titleId === null) return;
          show({ kind: "deduct", titleId, bills: [], byItself: true });
          focusAfter.current = "fixations";
        }}
      />
      <ContractLinkDialog
        open={visible && opened?.kind === "link"}
        onOpenChange={changeVisible}
        contract={opened?.kind === "link" ? contract : null}
        link={opened?.kind === "link" ? opened.link : null}
        onShowLinks={() => {
          window.setTimeout(() => {
            document.getElementById("ligacoes")?.scrollIntoView({ block: "start" });
            linksHeading.current?.focus();
          }, 0);
        }}
      />
      <CloseContractDialog
        target={opened?.kind === "close" ? contract : null}
        open={visible && opened?.kind === "close"}
        onOpenChange={changeVisible}
        onDone={() => {
          focusAfter.current = "page";
        }}
        onGone={refreshAll}
        onCloseAutoFocus={closeAutoFocus}
      />
      <ReopenContractDialog
        target={opened?.kind === "reopen" ? contract : null}
        open={visible && opened?.kind === "reopen"}
        onOpenChange={changeVisible}
        onCloseAutoFocus={closeAutoFocus}
      />
      <RemoveContractDialog
        target={opened?.kind === "remove" ? contract : null}
        open={visible && opened?.kind === "remove"}
        onOpenChange={changeVisible}
        onDone={leave}
        onGone={() => setVisible(false)}
        onGoTo={(section) => {
          focusAfter.current = section;
        }}
        onCloseAutoFocus={closeAutoFocus}
      />
      <RemoveFixationDialog
        target={opened?.kind === "remove-fixation" ? opened.fixation : null}
        open={visible && opened?.kind === "remove-fixation"}
        onOpenChange={changeVisible}
        onDone={() => {
          focusAfter.current = "fixations";
        }}
        onGone={refreshAll}
        onCloseAutoFocus={closeAutoFocus}
      />
      <ContractToleranceDialog
        open={visible && opened?.kind === "tolerance"}
        onOpenChange={changeVisible}
        contract={opened?.kind === "tolerance" ? contract : null}
      />
      <ContractNumberDialog
        open={visible && opened?.kind === "number"}
        onOpenChange={changeVisible}
        contract={opened?.kind === "number" ? contract : null}
        onGone={refreshContract}
      />
      <ContractBuyersDialog
        open={visible && opened?.kind === "buyers"}
        onOpenChange={changeVisible}
        contract={opened?.kind === "buyers" ? contract : null}
        onGone={refreshContract}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          if (buyersButton.current) buyersButton.current.focus();
          else focusPageHeading();
        }}
      />
      <SplitTicketDialog
        open={visible && opened?.kind === "split-ticket"}
        onOpenChange={changeVisible}
        contract={opened?.kind === "split-ticket" ? contract : null}
      />
      <BrokerDueDateDialog
        open={visible && opened?.kind === "broker-date"}
        onOpenChange={changeVisible}
        contractId={opened?.kind === "broker-date" ? contract.id : null}
        onGone={refreshContract}
      />
      <RegisterAdvanceDialog
        contract={contract}
        open={visible && opened?.kind === "advance"}
        onOpenChange={changeVisible}
        onRegistered={() => {
          focusAfter.current = "advances";
        }}
        onCloseAutoFocus={closeAutoFocus}
      />
      <LinkAdvanceDialog
        contract={contract}
        open={visible && opened?.kind === "link-advance"}
        onOpenChange={changeVisible}
        onLinked={() => {
          focusAfter.current = "advances";
        }}
        onCloseAutoFocus={closeAutoFocus}
      />
      <ReverseAdvanceDialog
        target={opened?.kind === "reverse-advance" ? opened.advance : null}
        open={visible && opened?.kind === "reverse-advance"}
        onOpenChange={changeVisible}
        onReversed={() => {
          focusAfter.current = "advances";
        }}
        onRefresh={() => void query.refetch()}
        onCloseAutoFocus={closeAutoFocus}
      />
      <DeductAdvanceDialog
        titleId={visible && opened?.kind === "deduct" ? opened.titleId : null}
        choice={opened?.kind === "deduct" ? { description: title, bills: opened.bills } : undefined}
        byItself={opened?.kind === "deduct" && opened.byItself}
        onClose={() => setVisible(false)}
        onDeducted={() => {
          focusAfter.current = "advances";
        }}
        onCloseAutoFocus={closeAutoFocus}
      />
      <UndoDeductionDialog
        target={opened?.kind === "undo-deduction" ? opened.deduction : null}
        open={visible && opened?.kind === "undo-deduction"}
        onOpenChange={changeVisible}
        onUndone={() => {
          focusAfter.current = "advances";
        }}
        onCloseAutoFocus={closeAutoFocus}
      />
      <ReturnAdvanceDialog
        contract={contract}
        open={visible && opened?.kind === "return-advance"}
        onOpenChange={changeVisible}
        onReturned={() => {
          focusAfter.current = "advances";
        }}
        onCloseAutoFocus={closeAutoFocus}
      />
      <ReverseReturnDialog
        target={opened?.kind === "reverse-return" ? opened.move : null}
        open={visible && opened?.kind === "reverse-return"}
        onOpenChange={changeVisible}
        onReversed={() => {
          focusAfter.current = "advances";
        }}
        onRefresh={() => void query.refetch()}
        onCloseAutoFocus={closeAutoFocus}
      />
      <RemoveLinkDialog
        target={removingLink}
        partnerName={removingLink ? linkPartner(removingLink, kind) : null}
        open={visible && opened?.kind === "remove-link"}
        onOpenChange={changeVisible}
        onDone={() => {
          focusAfter.current = "links";
        }}
        onGone={refreshAll}
        onCloseAutoFocus={closeAutoFocus}
      />
    </div>
  );
}

function RemovedContractView({ contract }: { contract: Contract }) {
  const [today] = useState(() => todayInBrasilia());
  const canRestore = useCan("contract:delete");
  const canSeeHistory = useCan("change_record:read");
  const [restoring, setRestoring] = useState(false);
  const copiesHeading = useRef<HTMLHeadingElement>(null);
  const title = contractTitle(contract);
  return (
    <div className="mx-auto flex w-full max-w-3xl min-w-0 flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        className="pb-0"
        title={title}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={contract.partner_name ?? REMOVED_PARTNER_LABEL} />}
        badges={
          <>
            <ContractKindBadge kind={contract.kind} />
            <StatusBadge variant="outline" icon={Trash2} label={REMOVED_CONTRACT_TEXTS.badge} />
          </>
        }
        actions={
          canSeeHistory ? (
            <RowActions
              label={CONTRACT_PAGE_TEXTS.more}
              actions={[{ kind: "link", label: "Ver histórico", href: historyPath("contract", contract.id) }]}
              visibleLabel
            />
          ) : undefined
        }
      />
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>
          <p>{`Contrato removido ${removedWhen(contract)}.`}</p>
          <p className="whitespace-pre-line wrap-anywhere">
            {contract.removal_reason ? `Motivo: ${contract.removal_reason}` : `${REMOVED_CONTRACT_TEXTS.noReason}.`}
          </p>
          {canRestore ? (
            <Button type="button" variant="outline" className="mt-2 max-sm:w-full" onClick={() => setRestoring(true)}>
              {REMOVED_CONTRACT_TEXTS.restore}
            </Button>
          ) : (
            <p>{CONTRACT_PAGE_TEXTS.askToRestore}</p>
          )}
        </AlertDescription>
      </Alert>
      <AboutSection contract={contract} today={today} />
      <SignedCopiesSection contract={contract} headingRef={copiesHeading} readOnly />
      {kindOfContract(contract.kind) === "sale" ? <QualitySection contract={contract} /> : null}
      <RestoreContractDialog target={contract} open={restoring} onOpenChange={setRestoring} />
    </div>
  );
}

function LoadingContract() {
  return (
    <div className="mx-auto w-full max-w-3xl">
      <div className="pb-3">
        <PageBreadcrumb trail={TRAIL} current="Contrato" />
      </div>
      <TitleSkeleton />
      <BlocksSkeleton blocks={4} />
      <Skeleton className="mt-8 h-32" />
      <Skeleton className="mt-8 h-24" />
    </div>
  );
}

function ContractLoader({ id }: { id: string }) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const contract = useContract(id);
  const contractError = usePageError(contract);
  const [removed, setRemoved] = useState<Contract | null>(null);
  const found = contract.error instanceof RemovedContractError ? contract.error.contract : null;
  if (found && found !== removed && (removed || contractError)) setRemoved(found);
  if (removed && contract.isSuccess) setRemoved(null);
  if (isForbidden(contractError)) return <ForbiddenState />;
  if (removed) {
    return isFarm && kindOfContract(removed.kind) === "purchase" ? (
      <NotAvailableState />
    ) : (
      <RemovedContractView contract={removed} />
    );
  }
  if (contract.isPending) return <LoadingContract />;
  if (isNotFound(contractError)) {
    return <NotFoundState listName={CONTRACT_PAGE_TEXTS.listLower} listHref={COMMERCIAL_PATHS.contracts} />;
  }
  if (!contract.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Contrato" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Contrato" />} />
        <ErrorAlert message={errorMessage(contract.error)} onRetry={() => void contract.refetch()} />
      </div>
    );
  }
  if (isFarm && kindOfContract(contract.data.kind) === "purchase") return <NotAvailableState />;
  return <ContractView contract={contract.data} query={contract} />;
}

export function ContractPage({ id }: { id: string }) {
  const canRead = useCan("contract:read");
  return canRead ? <ContractLoader id={id} /> : <ForbiddenState />;
}

