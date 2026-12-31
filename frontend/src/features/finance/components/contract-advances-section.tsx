"use client";

import { Link2, Undo2 } from "lucide-react";
import { useId, useState, type RefObject } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Money } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { formatDate, formatMoney } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import type {
  AdvanceReversal,
  ContractAdvance,
  ContractAdvanceMove,
  ContractAdvances,
} from "../api/contract-advances";
import type { Contract } from "../api/contracts";
import {
  ADVANCE_KIND_TEXTS,
  ADVANCE_TEXTS,
  advanceMovesLabel,
  advanceReversalText,
  loadOfText,
  otherDeductions,
  registeredByText,
  reverseAdvanceName,
  reverseReturnName,
  undoMoveName,
  unlinkAdvanceName,
} from "../lib/contract-advances";
import { kindOfContract, type ContractKind } from "../lib/contracts";
import { titleHref } from "../lib/paths";
import { SectionHeading } from "./contract-sections";
import type { DeductionToUndo } from "./deduct-advance-dialog";

const REVERSED_VALUE = "text-muted-foreground line-through";

function Figure({ label, value, note, main = false }: { label: string; value: number; note?: string; main?: boolean }) {
  return (
    <div className={cn("flex min-w-0 flex-col gap-0.5", main && "sm:order-last")}>
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className={cn("font-semibold", main ? "text-2xl" : "text-lg")}>
        <Money value={value} />
      </dd>
      {note ? <dd className="text-sm text-muted-foreground">{note}</dd> : null}
    </div>
  );
}

function Figures({ contract, advances }: { contract: Contract; advances: ContractAdvances }) {
  const texts = ADVANCE_KIND_TEXTS[kindOfContract(contract.kind)];
  const leftOver = contract.status === "closed" && advances.balance > 0;
  return (
    <dl className="flex flex-col gap-3 sm:flex-row sm:flex-wrap sm:gap-x-8">
      <Figure
        main
        label={leftOver ? texts.leftOver : ADVANCE_TEXTS.balance}
        value={advances.balance}
        note={leftOver ? texts.whoReturns : undefined}
      />
      <Figure label={texts.advanced} value={advances.advanced} />
      <Figure label={ADVANCE_TEXTS.deducted} value={advances.deducted} />
      {advances.returned > 0 ? <Figure label={ADVANCE_TEXTS.returned} value={advances.returned} /> : null}
    </dl>
  );
}

function Reversal({ reversal }: { reversal: AdvanceReversal }) {
  return (
    <p className="flex flex-wrap items-center gap-x-2 gap-y-1">
      <StatusBadge variant="secondary" icon={Undo2} label={ADVANCE_TEXTS.reversedBadge} />
      <span className="whitespace-pre-line text-muted-foreground">{advanceReversalText(reversal)}</span>
    </p>
  );
}

type UndoMove = (move: ContractAdvanceMove, offsetId: string, titleId: string) => void;
type ReverseReturn = (move: ContractAdvanceMove) => void;

function MoveLine({
  move,
  kind,
  onUndo,
  onReverseReturn,
}: {
  move: ContractAdvanceMove;
  kind: ContractKind;
  onUndo: UndoMove | null;
  onReverseReturn: ReverseReturn | null;
}) {
  const what = move.kind === "return" ? ADVANCE_TEXTS.returned : ADVANCE_TEXTS.deducted;
  const { offset_id: offsetId, title_id: titleId } = move;
  return (
    <li className="flex flex-wrap items-center gap-x-3 gap-y-1">
      <span className={cn("tabular-nums", move.reversal && REVERSED_VALUE)}>
        {[
          formatDate(move.moved_on),
          `${what} ${formatMoney(move.amount)}`,
          move.account_name,
          move.load_on ? loadOfText(move.load_on) : null,
        ]
          .filter(Boolean)
          .join(" · ")}
      </span>
      {move.title_id ? (
        <TextLink href={titleHref(move.title_id, kind === "purchase" ? "payable" : "receivable")}>
          {ADVANCE_TEXTS.seeTitle}
        </TextLink>
      ) : null}
      {onUndo && move.kind === "deduction" && !move.reversal && offsetId && titleId ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="max-sm:h-11 max-sm:w-full"
          aria-label={undoMoveName(move)}
          onClick={() => onUndo(move, offsetId, titleId)}
        >
          {ADVANCE_TEXTS.undo}
        </Button>
      ) : null}
      {onReverseReturn && move.kind === "return" && !move.reversal ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="max-sm:h-11 max-sm:w-full"
          aria-label={reverseReturnName(move)}
          onClick={() => onReverseReturn(move)}
        >
          {ADVANCE_TEXTS.reverse}
        </Button>
      ) : null}
      {move.reversal ? <Reversal reversal={move.reversal} /> : null}
    </li>
  );
}

function AdvanceRow({
  advance,
  kind,
  showReversed,
  onReverse,
  onUndo,
  onReverseReturn,
}: {
  advance: ContractAdvance;
  kind: ContractKind;
  showReversed: boolean;
  onReverse: ((advance: ContractAdvance) => void) | null;
  onUndo: UndoMove | null;
  onReverseReturn: ReverseReturn | null;
}) {
  const reasonId = useId();
  const inUse = advance.moves.some((move) => !move.reversal);
  const moves = advance.moves.filter((move) => showReversed || !move.reversal);
  return (
    <li className="flex flex-col gap-2 surface p-4 text-sm wrap-anywhere">
      <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-1">
        <h3 className={cn("text-base font-medium tabular-nums", advance.reversal && REVERSED_VALUE)}>
          {[formatDate(advance.paid_on), formatMoney(advance.amount), advance.account_name].filter(Boolean).join(" · ")}
        </h3>
        {advance.reversal ? null : (
          <span>
            {`${ADVANCE_TEXTS.rowBalance} `}
            <Money value={advance.balance} />
          </span>
        )}
      </div>
      {advance.linked ? (
        <StatusBadge variant="outline" icon={Link2} label={ADVANCE_TEXTS.linked} className="self-start" />
      ) : null}
      <p className="text-muted-foreground">{registeredByText(advance)}</p>
      {advance.reversal ? <Reversal reversal={advance.reversal} /> : null}
      {moves.length > 0 ? (
        <ul aria-label={advanceMovesLabel(advance)} className="flex flex-col gap-2 border-l pl-3">
          {moves.map((move) => (
            <MoveLine key={move.id} move={move} kind={kind} onUndo={onUndo} onReverseReturn={onReverseReturn} />
          ))}
        </ul>
      ) : null}
      {onReverse && !advance.reversal ? (
        <>
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="self-start aria-disabled:cursor-not-allowed aria-disabled:opacity-50 max-sm:h-11 max-sm:w-full"
            aria-label={advance.linked ? unlinkAdvanceName(advance) : reverseAdvanceName(advance)}
            aria-disabled={inUse || undefined}
            aria-describedby={inUse ? reasonId : undefined}
            onClick={() => {
              if (!inUse) onReverse(advance);
            }}
          >
            {advance.linked ? ADVANCE_TEXTS.unlink : ADVANCE_TEXTS.reverse}
          </Button>
          {inUse ? (
            <p id={reasonId} className="text-muted-foreground">
              {ADVANCE_TEXTS.inUse}
            </p>
          ) : null}
        </>
      ) : null}
    </li>
  );
}

function AdvancesList({
  contract,
  advances,
  onReverse,
  onUndo,
  onReverseReturn,
}: {
  contract: Contract;
  advances: ContractAdvances;
  onReverse: ((advance: ContractAdvance) => void) | null;
  onUndo: UndoMove | null;
  onReverseReturn: ReverseReturn | null;
}) {
  const checkboxId = useId();
  const [showReversed, setShowReversed] = useState(false);
  const kind = kindOfContract(contract.kind);
  const live = advances.items.filter((advance) => !advance.reversal);
  const hasReversed =
    live.length < advances.items.length || live.some((advance) => advance.moves.some((move) => move.reversal));
  const rows = showReversed ? advances.items : live;
  const saleToBeFixed = kind === "sale" && contract.pricing === "to_be_fixed" && contract.agreed_value == null;
  return (
    <>
      {live.length > 0 ? (
        <Figures contract={contract} advances={advances} />
      ) : (
        <p className="surface p-4 font-medium">{ADVANCE_TEXTS.none}</p>
      )}
      {saleToBeFixed && advances.balance > 0 ? (
        <p className="text-sm text-muted-foreground">{ADVANCE_TEXTS.saleToBeFixed}</p>
      ) : null}
      {hasReversed ? (
        <div className="flex min-h-11 items-center gap-2 md:min-h-9">
          <Checkbox
            id={checkboxId}
            checked={showReversed}
            onCheckedChange={(checked) => setShowReversed(checked === true)}
          />
          <Label htmlFor={checkboxId}>{ADVANCE_TEXTS.showReversed}</Label>
        </div>
      ) : null}
      {rows.length > 0 ? (
        <ul aria-labelledby="adiantamentos" className="flex flex-col gap-3">
          {rows.map((advance) => (
            <AdvanceRow
              key={advance.id}
              advance={advance}
              kind={kind}
              showReversed={showReversed}
              onReverse={onReverse}
              onUndo={onUndo}
              onReverseReturn={onReverseReturn}
            />
          ))}
        </ul>
      ) : null}
    </>
  );
}

export function ContractAdvancesSection({
  contract,
  advances,
  refreshing,
  failed,
  headingRef,
  onRetry,
  onRegister,
  onLink,
  onDeduct,
  onReturn,
  onReverse,
  onUndoDeduction,
  onReverseReturn,
}: {
  contract: Contract;
  advances: ContractAdvances;
  refreshing: boolean;
  failed: boolean;
  headingRef: RefObject<HTMLHeadingElement | null>;
  onRetry: () => void;
  onRegister: (() => void) | null;
  onLink: (() => void) | null;
  onDeduct: (() => void) | null;
  onReturn: (() => void) | null;
  onReverse: ((advance: ContractAdvance) => void) | null;
  onUndoDeduction: ((deduction: DeductionToUndo) => void) | null;
  onReverseReturn: ReverseReturn | null;
}) {
  return (
    <section aria-labelledby="adiantamentos" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SectionHeading id="adiantamentos" headingRef={headingRef}>
          {ADVANCE_TEXTS.section}
        </SectionHeading>
        <div className="flex flex-wrap gap-2 empty:hidden max-sm:w-full">
          {onRegister ? (
            <Button type="button" variant="outline" className="max-sm:w-full" onClick={onRegister}>
              {ADVANCE_TEXTS.register}
            </Button>
          ) : null}
          {onLink ? (
            <Button type="button" variant="outline" className="max-sm:w-full" onClick={onLink}>
              {ADVANCE_TEXTS.link}
            </Button>
          ) : null}
          {onDeduct ? (
            <Button type="button" variant="outline" className="max-sm:w-full" onClick={onDeduct}>
              {ADVANCE_TEXTS.deduct}
            </Button>
          ) : null}
          {onReturn ? (
            <Button type="button" variant="outline" className="max-sm:w-full" onClick={onReturn}>
              {ADVANCE_TEXTS.giveBack}
            </Button>
          ) : null}
        </div>
      </div>
      {failed ? (
        <ErrorAlert message={ADVANCE_TEXTS.loadError} onRetry={onRetry} />
      ) : (
        <div aria-busy={refreshing || undefined} className={cn("flex flex-col gap-3", refreshing && "opacity-60")}>
          <AdvancesList
            contract={contract}
            advances={advances}
            onReverse={onReverse}
            onReverseReturn={onReverseReturn}
            onUndo={
              onUndoDeduction
                ? (move, offsetId, titleId) =>
                    onUndoDeduction({
                      offsetId,
                      titleId,
                      amount: move.amount,
                      installments: 1,
                      others: otherDeductions(advances, move),
                    })
                : null
            }
          />
        </div>
      )}
    </section>
  );
}
