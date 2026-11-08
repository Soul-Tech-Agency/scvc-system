"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useRef } from "react";

import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";

import { useWithdrawals } from "../../api/withdrawals";
import { partnerContractPath } from "../lib/names";
import { isLinkable, partnerContractOf } from "../lib/withdrawal-fields";
import { PartnerContractLinkDialogs, useLinkDialogState } from "./partner-contract-link-menu";
import { useCanLinkPartnerContract } from "./partner-contract-link-row";

type TicketRef = { id: string; direction: string; stock_status: string };

export const TICKET_LINK_TEXTS = {
  linkable: (seller: string) => `Esta saída é uma retirada de ${seller}.`,
  linkedLoad: (number: string) => `Carga do contrato de sócio ${number}.`,
  link: "Ligar a contrato de sócio",
  change: "Trocar",
  unlink: "Desligar",
} as const;

/** Under the status sentence of an outbound ticket already in stock: the withdrawal's partner contract line and buttons. */
export function TicketPartnerContract({ ticket }: { ticket: TicketRef }) {
  const canReadWithdrawals = useCan("withdrawal:read");
  const applies = ticket.direction === "outbound" && ticket.stock_status === "posted";
  if (!applies || !canReadWithdrawals) return null;
  return <TicketPartnerContractLine ticketId={ticket.id} />;
}

function TicketPartnerContractLine({ ticketId }: { ticketId: string }) {
  const queryClient = useQueryClient();
  const canLink = useCanLinkPartnerContract();
  const canRead = useCan("partner_contract:read");
  const dialog = useLinkDialogState();
  const heading = useRef<HTMLParagraphElement>(null);
  const withdrawals = useWithdrawals({ ticket_id: ticketId });
  const withdrawal = withdrawals.data?.data[0];
  if (!withdrawal) return null;
  const contract = partnerContractOf(withdrawal);
  if (!contract && !isLinkable(withdrawal)) return null;

  const seller = withdrawal.producer_name ?? "sócio";
  const refresh = () => void queryClient.invalidateQueries({ queryKey: ["finance", "withdrawals"] });
  const target = { id: withdrawal.id, producer_name: withdrawal.producer_name };
  return (
    <div className="flex flex-col gap-2">
      <p ref={heading} tabIndex={-1}>
        {contract ? (
          <>
            {"Carga do contrato de sócio "}
            {canRead ? <TextLink href={partnerContractPath(contract.id)}>{contract.number}</TextLink> : contract.number}
            {"."}
          </>
        ) : (
          TICKET_LINK_TEXTS.linkable(seller)
        )}
      </p>
      {canLink ? (
        <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
          {contract ? (
            <>
              <Button
                type="button"
                variant="link"
                className="h-auto justify-start p-0 max-sm:h-11"
                aria-label={`Trocar o contrato de sócio da carga de ${seller}`}
                onClick={() => dialog.open({ kind: "link", withdrawal: target })}
              >
                {TICKET_LINK_TEXTS.change}
              </Button>
              <Button
                type="button"
                variant="link"
                className="h-auto justify-start p-0 max-sm:h-11"
                aria-label={`Desligar a carga de ${seller} do contrato de sócio ${contract.number}`}
                onClick={() => dialog.open({ kind: "unlink", withdrawal: target })}
              >
                {TICKET_LINK_TEXTS.unlink}
              </Button>
            </>
          ) : (
            <Button
              type="button"
              variant="outline"
              className="max-sm:h-11 max-sm:w-full"
              aria-label={`Ligar a carga de ${seller} a contrato de sócio`}
              onClick={() => dialog.open({ kind: "link", withdrawal: target })}
            >
              {TICKET_LINK_TEXTS.link}
            </Button>
          )}
        </div>
      ) : null}
      <PartnerContractLinkDialogs dialog={dialog.state} onClose={dialog.close} onDone={refresh} />
    </div>
  );
}

