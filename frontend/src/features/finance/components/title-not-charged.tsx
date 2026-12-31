"use client";

import { CircleSlash, Undo2 } from "lucide-react";
import { useRef, useState, type ReactNode, type RefObject } from "react";

import { Money } from "@/components/shared/formatted-values";
import { LabeledValue } from "@/components/shared/labeled-value";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useIsOwner } from "@/lib/account/active-company-context";
import { formatDate } from "@/lib/formatters";

import {
  canOfferNotCharged,
  isPairTitle,
  isNotChargedSettlement,
  liveNotChargedAmount,
  notChargedEntriesOf,
  type NotChargedEntry,
  type NotChargedTitle,
} from "../api/not-charged";
import type { TitleKind } from "../lib/labels";
import {
  INTERCOMPANY_NOT_CHARGED,
  NOT_CHARGED_KIND_TEXTS,
  NOT_CHARGED_REVERSE_TEXTS,
  NOT_CHARGED_TEXTS,
  OTHER_COMPANY,
  PAIR_TEXTS,
  notChargedLineText,
  notChargedSeal,
  notChargedWordsOf,
  reverseKindOf,
} from "../lib/not-charged-texts";
import { NotChargedDialog } from "./not-charged-dialog";
import type { RowAction } from "./row-actions";
import { ReverseNotChargedDialog, type ReverseNotChargedTarget } from "./reverse-not-charged-dialog";

export const NOT_CHARGED_SECTION_ID = "nao-cobrado";

export function NotChargedSealBadge({ kind, amount }: { kind: TitleKind; amount: number }) {
  return <StatusBadge variant="secondary" icon={CircleSlash} label={notChargedSeal(kind, amount)} />;
}

function linePrefix(entry: NotChargedEntry, kind: TitleKind): string {
  if (entry.purpose === INTERCOMPANY_NOT_CHARGED) return NOT_CHARGED_TEXTS.intercompanyPrefix;
  return NOT_CHARGED_KIND_TEXTS[kind].state;
}

export function NotChargedLine({
  entry,
  kind,
  company = null,
  action,
}: {
  entry: NotChargedEntry;
  kind: TitleKind;
  company?: string | null;
  action?: ReactNode;
}) {
  return (
    <li className="flex flex-col gap-2 p-3 sm:flex-row sm:items-start sm:justify-between sm:gap-4">
      <div className="flex min-w-0 flex-col gap-1 text-sm wrap-anywhere">
        <p className="tabular-nums">
          {notChargedLineText(linePrefix(entry, kind), entry.amount, entry.reason, entry.created_by_name, entry.settled_on)}
        </p>
        {entry.purpose === INTERCOMPANY_NOT_CHARGED ? (
          <p className="text-muted-foreground">{PAIR_TEXTS.together(company ?? OTHER_COMPANY)}</p>
        ) : null}
        {entry.reversed ? (
          <p className="text-muted-foreground">
            {NOT_CHARGED_TEXTS.reversedLine(entry.reversed.by_name, formatDate(entry.reversed.at), entry.reversed.reason)}
          </p>
        ) : null}
      </div>
      {entry.reversed ? (
        <StatusBadge
          variant="secondary"
          icon={Undo2}
          label={NOT_CHARGED_TEXTS.reversedBadge}
          className="shrink-0 self-start"
        />
      ) : (
        action
      )}
    </li>
  );
}

function NotChargedSection({
  title,
  kind,
  canReverse,
  headingRef,
  onReverse,
}: {
  title: NotChargedTitle;
  kind: TitleKind;
  canReverse: boolean;
  headingRef: RefObject<HTMLHeadingElement | null>;
  onReverse: (entry: NotChargedEntry) => void;
}) {
  const entries = notChargedEntriesOf(title);
  if (entries.length === 0) return null;
  return (
    <section aria-labelledby={NOT_CHARGED_SECTION_ID} data-full-width className="flex flex-col gap-3">
      <h2
        id={NOT_CHARGED_SECTION_ID}
        ref={headingRef}
        tabIndex={-1}
        className="rounded-sm text-lg font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        {NOT_CHARGED_TEXTS.section}
      </h2>
      <ul aria-labelledby={NOT_CHARGED_SECTION_ID} className="flex flex-col divide-y surface">
        {entries.map((entry) => (
          <NotChargedLine
            key={entry.offset_id}
            entry={entry}
            kind={kind}
            company={title.counterpart_company_name}
            action={
              canReverse && (entry.purpose !== INTERCOMPANY_NOT_CHARGED || entry.intercompany_settlement_id) ? (
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  aria-label={NOT_CHARGED_REVERSE_TEXTS[reverseKindOf(entry.purpose)].buttonName(entry.settled_on, entry.amount)}
                  className="shrink-0 max-sm:h-11 max-sm:w-full"
                  onClick={() => onReverse(entry)}
                >
                  {NOT_CHARGED_TEXTS.reverse}
                </Button>
              ) : null
            }
          />
        ))}
      </ul>
    </section>
  );
}

export function useTitleNotCharged(title: NotChargedTitle, kind: TitleKind, companyId?: string) {
  const isOwner = useIsOwner();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const done = useRef(false);
  const [charging, setCharging] = useState(false);
  const [reversing, setReversing] = useState<ReverseNotChargedTarget | null>(null);
  const live = liveNotChargedAmount(title);
  const pair = isPairTitle(title);
  const words = notChargedWordsOf(kind, title.origin);
  const texts = NOT_CHARGED_KIND_TEXTS[words];
  const offered = pair ? isOwner && title.can_not_charge_pair === true : canOfferNotCharged(title, isOwner);

  const action: RowAction | null = offered
    ? { kind: "select", label: texts.action, onSelect: () => setCharging(true) }
    : null;

  const focusSection = (event: Event) => {
    if (!done.current) return;
    done.current = false;
    if (!headingRef.current) return;
    event.preventDefault();
    headingRef.current.focus();
  };

  const moneySettlements = title.settlements.some(
    (settlement) => !settlement.deleted_at && !isNotChargedSettlement(settlement),
  );

  return {
    action,
    live,
    removeHint:
      live > 0 && !moneySettlements
        ? isOwner
          ? NOT_CHARGED_TEXTS.hasNotCharged
          : NOT_CHARGED_TEXTS.hasNotChargedAsk
        : null,
    seal: live > 0 && title.status !== "not_charged" ? <NotChargedSealBadge kind={words} amount={live} /> : null,
    row:
      live > 0 ? (
        <LabeledValue
          label={texts.state}
          value={
            <TextLink href={`#${NOT_CHARGED_SECTION_ID}`}>
              <Money value={live} />
            </TextLink>
          }
        />
      ) : null,
    section: (
      <NotChargedSection
        title={title}
        kind={kind}
        canReverse={isOwner}
        headingRef={headingRef}
        onReverse={(entry) =>
          setReversing({
            entry,
            titleId: title.id,
            description: title.description,
            company: title.counterpart_company_name,
            version: title.version,
            loads: title.payment_loads,
          })
        }
      />
    ),
    dialogs: (
      <>
        <NotChargedDialog
          titleId={charging ? title.id : null}
          companyId={companyId}
          onOpenChange={setCharging}
          onDone={() => {
            done.current = true;
          }}
          onCloseAutoFocus={focusSection}
        />
        <ReverseNotChargedDialog
          target={reversing}
          companyId={companyId}
          onOpenChange={(open) => {
            if (!open) setReversing(null);
          }}
          onDone={() => {
            done.current = true;
          }}
          onCloseAutoFocus={focusSection}
        />
      </>
    ),
  };
}
