"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { ReverseMovementDialog } from "@/components/shared/reverse-movement-dialog";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { useCompanies } from "@/lib/account/queries";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { usePageError } from "@/lib/page-hold";
import { isGrain } from "@/lib/product-categories";
import {
  manualReversal,
  movementKeys,
  reversibleRecord,
  type ManualReversal,
  type Movement,
  type MovementLine,
  type ReversibleRecord,
} from "@/lib/records/movements";
import { productUnitSymbol, type QuantityUnit } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";

import { useMovement } from "../api/movements";
import {
  NOT_FOR_GRAIN_TEXT,
  OTHER_COMPANY_LABEL,
  TRANSFER_PURPOSE_LABELS,
  harvestText,
  ownerText,
} from "../lib/labels";
import { GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE } from "../lib/grain-debt-charge-reversal";
import { isBetweenCompanies, movementTitle, primaryLine } from "../lib/movement-view";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { ManualReverseDialog } from "./manual-reverse-dialog";
import { MovementBadges } from "./movement-kind-badge";
import { OriginText, originHref, useOriginLinks } from "./origin-text";
import { SettledTitleWarning } from "./settled-title-warning";
import { TextLink } from "@/components/shared/text-link";

const LIST_PATH = "/estoque/movimentos";
const TRAIL = [{ label: "Movimentos", href: LIST_PATH }] as const;
const OTHER_PRODUCT = "Produto de outra companhia";

type LineView = {
  line: MovementLine;
  own: boolean;
  company: string;
};

function useCompanyName(companyId: string): (id: string) => string {
  const active = useActiveCompany();
  const companies = useCompanies();
  return (id) => {
    if (id === companyId) return active?.company.name ?? OTHER_COMPANY_LABEL;
    return companies.data?.find((company) => company.id === id)?.name ?? OTHER_COMPANY_LABEL;
  };
}

function LineQuantity({ line, unit, grain }: { line: MovementLine; unit: QuantityUnit | null; grain: boolean }) {
  if (!unit) return <span className="tabular-nums">{line.quantity}</span>;
  return (
    <Quantity
      value={line.quantity}
      unit={unit}
      signed
      also={grain && unit === "kg" ? "sc" : undefined}
      abbr={grain}
      className="items-end"
    />
  );
}

function LineCost({ line, grain }: { line: MovementLine; grain: boolean }) {
  if (grain) return <EmptyValue hiddenText={NOT_FOR_GRAIN_TEXT} />;
  return <Money value={Math.abs(line.cost)} />;
}

function LineProduct({ view }: { view: LineView }) {
  if (!view.own) return <span className="text-muted-foreground">{OTHER_PRODUCT}</span>;
  return <>{view.line.product_name ?? ""}</>;
}

function LineOwner({ view }: { view: LineView }) {
  return view.own ? <>{ownerText(view.line)}</> : <EmptyValue />;
}

function LineHarvest({ view, grain }: { view: LineView; grain: boolean }) {
  if (!grain || !view.own) return <EmptyValue />;
  return <>{harvestText({ ...view.line, category: "grain" })}</>;
}

function MovementLines({ movement, companyId }: { movement: Movement; companyId: string }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const companyName = useCompanyName(companyId);
  const main = primaryLine(movement, companyId);
  const grain = isGrain(main?.category);
  const unit = productUnitSymbol(main?.unit);
  const between = isBetweenCompanies(movement);
  const views: LineView[] = movement.lines.map((line) => ({
    line,
    own: line.company_id === companyId,
    company: companyName(line.company_id),
  }));

  if (!isDesktop) {
    return (
      <ul aria-label="Linhas do movimento" className="flex flex-col gap-3">
        {views.map((view) => (
          <li key={view.line.line} className="surface p-4">
            <h3 className="mb-3 text-base font-semibold">
              <LineProduct view={view} />
            </h3>
            <LabeledValueList>
              {between ? <LabeledValue label="Companhia" value={view.company} /> : null}
              <LabeledValue label="Dono" value={<LineOwner view={view} />} />
              <LabeledValue label="Safra" value={<LineHarvest view={view} grain={grain} />} />
              <LabeledValue
                label="Quantidade"
                value={<LineQuantity line={view.line} unit={unit} grain={grain} />}
              />
              <LabeledValue label="Custo" value={<LineCost line={view.line} grain={grain} />} />
            </LabeledValueList>
          </li>
        ))}
      </ul>
    );
  }

  return (
    <div className="surface overflow-clip">
      <Table>
        <caption className="sr-only">Linhas do movimento</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            {between ? (
              <TableHead scope="col" className="bg-muted px-3">
                Companhia
              </TableHead>
            ) : null}
            <TableHead scope="col" className="bg-muted px-3">
              Produto
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              Dono
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              Safra
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              Quantidade
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              Custo
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {views.map((view) => (
            <TableRow key={view.line.line} className="hover:bg-accent">
              {between ? <TableCell className="px-3 py-2 whitespace-normal">{view.company}</TableCell> : null}
              <TableCell className="px-3 py-2 whitespace-normal">
                <LineProduct view={view} />
              </TableCell>
              <TableCell className="px-3 py-2 whitespace-normal">
                <LineOwner view={view} />
              </TableCell>
              <TableCell className="px-3 py-2 whitespace-normal">
                <LineHarvest view={view} grain={grain} />
              </TableCell>
              <TableCell className="px-3 py-2 text-right tabular-nums">
                <LineQuantity line={view.line} unit={unit} grain={grain} />
              </TableCell>
              <TableCell className="px-3 py-2 text-right tabular-nums">
                <LineCost line={view.line} grain={grain} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function MovementFacts({ movement, companyId }: { movement: Movement; companyId: string }) {
  const canSeeCosts = useCan("harvest:read");
  const main = primaryLine(movement, companyId);
  const inCompany = movement.kind === "transfer" && !isBetweenCompanies(movement);
  const outsideGrain = !isGrain(main?.category);
  return (
    <LabeledValueList>
      <LabeledValue label="Aconteceu em" value={<DateTime value={movement.occurred_at} />} />
      <LabeledValue label="Registrado em" value={<DateTime value={movement.created_at} />} />
      <LabeledValue label="Origem" value={<OriginText movement={movement} />} />
      {movement.origin === "reversal" && movement.origin_id ? (
        <LabeledValue
          label="Estorno do movimento"
          value={<TextLink href={`${LIST_PATH}/${movement.origin_id}`}>Ver o movimento original</TextLink>}
        />
      ) : null}
      {movement.reversed_by_id ? (
        <LabeledValue
          label="Estornado por"
          value={<TextLink href={`${LIST_PATH}/${movement.reversed_by_id}`}>Ver o estorno</TextLink>}
        />
      ) : null}
      {inCompany && movement.transfer_purpose ? (
        <LabeledValue label="Objetivo" value={TRANSFER_PURPOSE_LABELS[movement.transfer_purpose]} />
      ) : null}
      {movement.kind === "exit" && movement.counterparty_id ? (
        <LabeledValue label="Comprador" value={movement.counterparty_name} />
      ) : null}
      {outsideGrain && movement.used_in_harvest_id ? (
        <LabeledValue
          label="Usado na safra"
          value={
            canSeeCosts ? (
              <TextLink href={`/estoque/safras/${movement.used_in_harvest_id}/custos`}>
                {movement.used_in_harvest_name ?? ""}
              </TextLink>
            ) : (
              movement.used_in_harvest_name
            )
          }
        />
      ) : null}
      {movement.reason ? <LabeledValue label="Motivo" value={movement.reason} /> : null}
    </LabeledValueList>
  );
}

function isGrainDebtCharge(movement: Movement): boolean {
  return movement.origin === "grain_debt" && movement.transfer_purpose === "sale";
}

function HowToFix({ movement }: { movement: Movement }) {
  const canRegister = useCan("movement:create");
  const links = useOriginLinks();
  let text: string;
  let actions: { label: string; href: string }[] = [];
  const manual = manualReversal(movement);
  if (isGrainDebtCharge(movement)) {
    text = GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE
      ? "Só o dono estorna esta cobrança, em Dívidas de grão, na aba Histórico."
      : "Por enquanto a cobrança de uma dívida de grão não pode ser estornada.";
    actions = [{ label: "Ver o histórico das dívidas", href: "/estoque/dividas-de-grao?aba=historico" }];
  } else if (reversibleRecord(movement) || manual) {
    const harvest = manual && manual !== "adjustment" ? movement.used_in_harvest_name : null;
    const restored = harvest
      ? `O estoque volta ao que era, o custo sai da safra ${harvest} e o movimento original continua no histórico.`
      : "O estoque volta ao que era e o movimento original continua no histórico.";
    text = canRegister
      ? `Se este movimento foi registrado por engano, você pode estornar. ${restored}`
      : "Quem pode registrar movimentos pode estornar este movimento. O estoque volta ao que era e o movimento original continua no histórico.";
  } else if (
    movement.origin === "grain_debt" &&
    (movement.transfer_purpose === "correction" || movement.transfer_purpose === "debt_waived")
  ) {
    const what = movement.transfer_purpose === "correction" ? "este abatimento" : "este «Não cobrar»";
    text = `Só o dono estorna ${what}, em Dívidas de grão, na aba Histórico.`;
    actions = [{ label: "Ver o histórico das dívidas", href: "/estoque/dividas-de-grao?aba=historico" }];
  } else if (movement.kind === "transfer" && movement.transfer_purpose === "correction") {
    text = "Uma correção se desfaz com outra correção.";
    if (canRegister) {
      actions = [{ label: "Registrar outra correção", href: `${LIST_PATH}/novo?tipo=transfer` }];
    }
  } else if (movement.origin === "harvest_closing") {
    text =
      "Este ajuste vem do fechamento da safra e não pode ser estornado. Se estiver errado, registre outro ajuste.";
    const href = originHref(movement, links);
    if (href) actions.push({ label: "Ver o fechamento", href });
    if (canRegister) actions.push({ label: "Registrar ajuste", href: `${LIST_PATH}/novo?tipo=adjustment` });
  } else if (movement.origin === "ticket" || movement.origin === "ticket_residue") {
    text =
      "Este movimento veio de um ticket da balança. Para desfazer, desfaça o lançamento no ticket.";
    const href = originHref(movement, links);
    if (href) actions = [{ label: "Ver o ticket", href }];
  } else {
    text =
      "Este movimento não pode ser estornado. Para corrigir um erro, registre um ajuste ou uma transferência de correção.";
    if (canRegister) {
      actions = [
        { label: "Registrar ajuste", href: `${LIST_PATH}/novo?tipo=adjustment` },
        { label: "Registrar transferência", href: `${LIST_PATH}/novo?tipo=transfer` },
      ];
    }
  }
  return (
    <section aria-labelledby="como-corrigir" className="flex flex-col gap-3">
      <h2 id="como-corrigir" className="text-lg font-semibold tracking-tight">
        Como corrigir
      </h2>
      <p className="max-w-prose">{text}</p>
      {actions.length > 0 ? (
        <div className="flex flex-wrap gap-x-4 gap-y-2">
          {actions.map((action) => (
            <TextLink key={action.label} href={action.href} className="max-md:py-3">
              {action.label}
            </TextLink>
          ))}
        </div>
      ) : null}
    </section>
  );
}

function MovementSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-8 w-64 max-w-full" />
      {Array.from({ length: 4 }, (_, index) => (
        <Skeleton key={index} className="h-6" />
      ))}
      <Skeleton className="h-24" />
    </div>
  );
}

function MovementDetail({ id }: { id: string }) {
  const companyId = useActiveCompany()?.company.id ?? "";
  const queryClient = useQueryClient();
  const movement = useMovement(id);
  const movementError = usePageError(movement);
  const canReverse = useCan("movement:create");
  const canSeeHistory = useCan("change_record:read");
  const [reversing, setReversing] = useState(false);
  const [reversed, setReversed] = useState(false);
  const [dialogRecord, setDialogRecord] = useState<ReversibleRecord | null>(null);
  const [manualDialog, setManualDialog] = useState<ManualReversal | null>(null);

  if (movement.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Movimento" />
        </div>
        <MovementSkeleton />
      </div>
    );
  }
  if (isForbidden(movementError)) return <ForbiddenState />;
  if (isNotFound(movementError)) return <NotFoundState listName="movimentos" listHref={LIST_PATH} />;
  if (!movement.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Movimento" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Movimento" />} />
        <ErrorAlert message={errorMessage(movement.error)} onRetry={() => void movement.refetch()} />
      </div>
    );
  }

  const data = movement.data;
  const title = movementTitle(data, companyId);
  const record = isGrainDebtCharge(data) ? null : reversibleRecord(data);
  const manual = manualReversal(data);
  const main = primaryLine(data, companyId);
  const reverseButton =
    (record || manual) && canReverse ? (
      <Button
        type="button"
        variant="outline"
        className="max-sm:w-full"
        onClick={() => {
          setReversed(false);
          setDialogRecord(record);
          setManualDialog(manual);
          setReversing(true);
        }}
      >
        Estornar
      </Button>
    ) : null;

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        className="pb-0"
        badges={<MovementBadges kind={data.kind} reversed={data.reversed_by_id !== null} />}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />}
        actions={reverseButton}
      />
      <section aria-labelledby="o-movimento" className="flex flex-col gap-4">
        <h2 id="o-movimento" className="text-lg font-semibold tracking-tight">
          O movimento
        </h2>
        <MovementFacts movement={data} companyId={companyId} />
      </section>
      <section aria-labelledby="linhas" className="flex flex-col gap-4">
        <h2 id="linhas" className="text-lg font-semibold tracking-tight">
          Linhas do movimento
        </h2>
        <MovementLines movement={data} companyId={companyId} />
      </section>
      {data.reversed_by_id === null ? <HowToFix movement={data} /> : null}
      {canSeeHistory ? (
        <TextLink
          href={`/auditoria/alteracoes?entidade=movement&registro=${data.id}`}
          className="self-start max-md:py-3"
        >
          Ver o histórico deste movimento
        </TextLink>
      ) : null}
      {manualDialog ? (
        <ManualReverseDialog
          open={reversing}
          onOpenChange={setReversing}
          kind={manualDialog}
          movement={data}
          line={main ?? null}
          onReversed={(next) => {
            queryClient.setQueryData(movementKeys.detail(data.id), next);
            setReversed(true);
          }}
          onCloseAutoFocus={(event) => {
            if (!reversed) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
      {dialogRecord ? (
        <ReverseMovementDialog
          open={reversing}
          onOpenChange={setReversing}
          movementId={data.id}
          record={dialogRecord}
          productName={main?.product_name ?? null}
          notice={<SettledTitleWarning movement={data} record={dialogRecord} />}
          onReversed={(next) => {
            queryClient.setQueryData(movementKeys.detail(data.id), next);
            setReversed(true);
          }}
          onCloseAutoFocus={(event) => {
            if (!reversed) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
    </div>
  );
}

export function MovementPage({ id }: { id: string }) {
  const canRead = useCan("movement:read");
  return canRead ? <MovementDetail id={id} /> : <ForbiddenState />;
}
