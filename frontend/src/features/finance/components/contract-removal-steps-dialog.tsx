"use client";

import type { ReactNode } from "react";

import { CLOSE_LABEL } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { useReturnFocus } from "@/lib/use-return-focus";

import type { Contract } from "../api/contracts";
import { contractRemovalSteps, type RemovalStep } from "../lib/contract-removal";
import { CONTRACT_KIND_TEXTS, kindOfContract } from "../lib/contracts";
import { contractDeliveriesPath, contractPath } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";

export const REMOVAL_STEPS_TEXTS = {
  title: "Ainda não dá para remover",
  intro: "Desfaça nesta ordem e tente de novo:",
  settlements: "Estorne as baixas (pagamentos e recebimentos) das contas deste contrato e das cargas dele.",
  reopen: "Reabra o contrato, em “Mais ações”.",
  askReopen: "Peça ao dono para reabrir o contrato.",
  charge: "A cobrança da diferença fica como Estornada.",
  sales: "Tire as cargas do contrato: em cada venda, use “Dividir entre contratos” ou cancele a venda.",
  askSales: "Peça a quem pode dividir ou cancelar as vendas para tirar as cargas do contrato.",
  purchases: "Estorne as compras do contrato.",
  askPurchases: "Peça a quem pode estornar as compras do contrato.",
  fixations: "Remova as fixações.",
  askFixations: "Peça a quem pode remover as fixações.",
  advance: "Estorne o adiantamento.",
  linkedAdvance: "Desligue do contrato o lançamento ligado como adiantamento.",
  splitLoad: "Uma carga dividida e já desfeita ainda conta enquanto o pagamento da parte dela existir.",
  toFixations: "Ir para Fixações",
  toAdvances: "Ir para Adiantamentos",
  openContract: "Abrir o contrato",
};

export type RemovalSection = "fixations" | "advances";

const OWN_LINE = "flex w-fit items-center max-md:min-h-11";
const ON_ITS_PAGE: readonly RemovalStep[] = ["reopen", "fixations", "advance"];

export function ContractRemovalStepsDialog({
  contract,
  refusal,
  open,
  onClose,
  onGoTo,
  onCloseAutoFocus,
}: {
  contract: Contract;
  refusal: string | null;
  open: boolean;
  onClose: () => void;
  onGoTo?: (section: RemovalSection) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const isOwner = useIsOwner();
  const advice = useSettlementAdvice();
  const kind = kindOfContract(contract.kind);
  const canSeeLoads = useCan(kind === "sale" ? "sale:read" : "purchase:read");
  const canUndoLoads = useCan(kind === "sale" ? "sale:update" : "movement:create");
  const canSeeFixations = useCan("fixation:read");
  const canRemoveFixations = useCan("fixation:delete");
  const known = contractRemovalSteps(contract);
  const steps: RemovalStep[] = known.length > 0 ? known : ["settlements"];
  const [undoLoads, askLoads] =
    kind === "sale"
      ? [REMOVAL_STEPS_TEXTS.sales, REMOVAL_STEPS_TEXTS.askSales]
      : [REMOVAL_STEPS_TEXTS.purchases, REMOVAL_STEPS_TEXTS.askPurchases];

  const live = (contract.advances?.items ?? []).filter((advance) => !advance.reversal);
  const undoAdvances = [
    live.length === 0 || live.some((advance) => !advance.linked) ? REMOVAL_STEPS_TEXTS.advance : null,
    live.some((advance) => advance.linked) ? REMOVAL_STEPS_TEXTS.linkedAdvance : null,
  ].filter((text) => text !== null);

  const jump = (label: string, section: RemovalSection) =>
    onGoTo ? (
      <Button
        type="button"
        variant="link"
        className="h-auto px-0 max-md:min-h-11"
        onClick={() => {
          onGoTo(section);
          onClose();
        }}
      >
        {label}
      </Button>
    ) : null;

  const content: Record<RemovalStep, ReactNode> = {
    settlements: advice(REMOVAL_STEPS_TEXTS.settlements),
    reopen: [
      isOwner ? REMOVAL_STEPS_TEXTS.reopen : REMOVAL_STEPS_TEXTS.askReopen,
      contract.shortfall ? REMOVAL_STEPS_TEXTS.charge : null,
    ]
      .filter(Boolean)
      .join(" "),
    loads: (
      <>
        <span className="block">{canUndoLoads ? undoLoads : askLoads}</span>{" "}
        {canSeeLoads ? (
          <TextLink href={contractDeliveriesPath(kind, contract.id)} className={OWN_LINE} onClick={onClose}>
            {`Ver as ${CONTRACT_KIND_TEXTS[kind].operations} deste contrato`}
          </TextLink>
        ) : null}
      </>
    ),
    fixations: (
      <>
        <span className="block">
          {canRemoveFixations ? REMOVAL_STEPS_TEXTS.fixations : REMOVAL_STEPS_TEXTS.askFixations}
        </span>{" "}
        {canSeeFixations ? jump(REMOVAL_STEPS_TEXTS.toFixations, "fixations") : null}
      </>
    ),
    advance: (
      <>
        <span className="block">{undoAdvances.map(advice).join(" ")}</span>{" "}
        {jump(REMOVAL_STEPS_TEXTS.toAdvances, "advances")}
      </>
    ),
  };

  return (
    <AlertDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
    >
      <AlertDialogContent onOpenAutoFocus={returnFocus.onOpenAutoFocus} onCloseAutoFocus={returnFocus.onCloseAutoFocus}>
        <AlertDialogHeader>
          <AlertDialogTitle>{REMOVAL_STEPS_TEXTS.title}</AlertDialogTitle>
          <AlertDialogDescription asChild>
            <div className="flex flex-col gap-3">
              {refusal ? <p className="text-foreground">{refusal}</p> : null}
              <p>{REMOVAL_STEPS_TEXTS.intro}</p>
              <ol className="flex list-decimal flex-col gap-2 pl-5">
                {steps.map((step) => (
                  <li key={step}>{content[step]}</li>
                ))}
              </ol>
              {refusal ? <p>{REMOVAL_STEPS_TEXTS.splitLoad}</p> : null}
              {!onGoTo && steps.some((step) => ON_ITS_PAGE.includes(step)) ? (
                <TextLink href={contractPath(contract.id)} className={OWN_LINE} onClick={onClose}>
                  {REMOVAL_STEPS_TEXTS.openContract}
                </TextLink>
              ) : null}
            </div>
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>{CLOSE_LABEL}</AlertDialogCancel>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
