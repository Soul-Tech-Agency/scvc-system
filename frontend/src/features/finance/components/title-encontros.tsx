"use client";

import { ArrowLeftRight, Undo2 } from "lucide-react";
import { useRef, useState, type RefObject } from "react";

import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useIsOwner } from "@/lib/account/active-company-context";
import { formatDate } from "@/lib/formatters";

import type { TitleEncontro } from "../api/encontros";
import type { TitleWithPaymentAccount } from "../api/titles";
import {
  ENCONTRO_LABEL,
  ENCONTRO_LIST_TEXTS as TEXTS,
  ENCONTRO_REVERSE_TEXTS,
} from "../lib/encontro-texts";
import type { TitleKind } from "../lib/labels";
import { takesNothingMore } from "../lib/no-longer-owed";
import { memberName } from "../lib/not-charged-texts";
import { titleHref } from "../lib/paths";
import { shortText } from "../lib/text-limits";
import { EncontroDialog } from "./encontro-dialog";
import { EncontroReverseDialog, type EncontroReverseTarget } from "./encontro-reverse-dialog";

function Counterpart({ encontro }: { encontro: TitleEncontro }) {
  const other = encontro.counterpart;
  if (!other?.description) return <>{TEXTS.hiddenTitle}</>;
  const kind: TitleKind = other.kind === "receivable" ? "receivable" : "payable";
  return (
    <>
      {`${TEXTS.counterpart[kind]} `}
      <TextLink href={titleHref(other.title_id, kind)}>{`“${shortText(other.description)}”`}</TextLink>
      {`, parcela ${other.installment_number}`}
    </>
  );
}

export function useTitleEncontros(
  title: TitleWithPaymentAccount,
  kind: TitleKind,
  headingRef: RefObject<HTMLHeadingElement | null>,
) {
  const isOwner = useIsOwner();
  const done = useRef(false);
  const [opening, setOpening] = useState(false);
  const [reversing, setReversing] = useState<EncontroReverseTarget | null>(null);
  const encontros = title.encontros ?? [];
  const live = encontros.some((encontro) => !encontro.reversed);

  const onDone = () => {
    done.current = true;
  };
  const focusHeading = (event: Event) => {
    if (!done.current) return;
    done.current = false;
    if (!headingRef.current) return;
    event.preventDefault();
    headingRef.current.focus();
  };

  return {
    removeHint: live ? (isOwner ? TEXTS.removeHint : TEXTS.removeHintAsk) : null,
    button: title.can_encontro && !takesNothingMore(title) ? (
      <Button type="button" variant="outline" className="max-sm:w-full" onClick={() => setOpening(true)}>
        <ArrowLeftRight aria-hidden="true" />
        {ENCONTRO_LABEL}
      </Button>
    ) : null,
    section:
      encontros.length > 0 ? (
        <section aria-labelledby="encontros" data-full-width className="flex flex-col gap-3">
          <h2 id="encontros" className="text-lg font-semibold">
            {TEXTS.heading}
          </h2>
          <ul aria-labelledby="encontros" className="flex flex-col gap-3">
            {encontros.map((encontro) => (
              <li key={encontro.offset_id} className="flex flex-col gap-2 surface p-3 text-sm wrap-anywhere">
                <h3 className="font-medium tabular-nums">
                  {TEXTS.line(encontro.settled_on, encontro.amount, encontro.installment_number)}
                </h3>
                <span>
                  <Counterpart encontro={encontro} />
                </span>
                {encontro.reason ? <span>{TEXTS.reason(encontro.reason)}</span> : null}
                {encontro.reversed ? (
                  <>
                    <StatusBadge variant="secondary" icon={Undo2} label={TEXTS.reversedBadge} className="self-start" />
                    <span className="text-muted-foreground">
                      {TEXTS.reversedLine(
                        memberName(encontro.reversed.by_name),
                        formatDate(encontro.reversed.at),
                        encontro.reversed.reason ?? "",
                      )}
                    </span>
                  </>
                ) : isOwner ? (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="self-start max-sm:h-11 max-sm:w-full"
                    aria-label={ENCONTRO_REVERSE_TEXTS.buttonName(encontro.settled_on, encontro.amount)}
                    onClick={() =>
                      setReversing({
                        offsetId: encontro.offset_id,
                        titleId: title.id,
                        version: title.version,
                        description: title.description,
                        settledOn: encontro.settled_on,
                        amount: encontro.amount,
                        partnerPurged: encontro.partner_purged,
                        loads: title.payment_loads,
                      })
                    }
                  >
                    {ENCONTRO_REVERSE_TEXTS.reverse}
                  </Button>
                ) : null}
              </li>
            ))}
          </ul>
          <p className="text-sm text-muted-foreground">{TEXTS.explained}</p>
        </section>
      ) : null,
    dialogs: (
      <>
        <EncontroDialog
          title={title}
          kind={kind}
          open={opening}
          onOpenChange={setOpening}
          onDone={onDone}
          onCloseAutoFocus={focusHeading}
        />
        <EncontroReverseDialog
          target={reversing}
          onOpenChange={(open) => {
            if (!open) setReversing(null);
          }}
          onDone={onDone}
          onCloseAutoFocus={focusHeading}
        />
      </>
    ),
  };
}
