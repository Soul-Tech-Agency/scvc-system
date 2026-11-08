"use client";

import { useState } from "react";

import { LabeledValue } from "@/components/shared/labeled-value";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";

import { PARTNER_CONTRACT_LABEL, partnerContractPath } from "../lib/names";
import { isLinkable, partnerContractOf } from "../lib/withdrawal-fields";
import { PartnerContractLinkDialog, UnlinkPartnerContractDialog } from "./partner-contract-link-dialog";

export function useCanLinkPartnerContract(): boolean {
  const update = useCan("partner_contract:update");
  const withdrawalUpdate = useCan("withdrawal:update");
  return update || withdrawalUpdate;
}

type Withdrawal = { id: string; producer_name?: string | null; producer_id?: string | null; product_id?: string | null; product_name?: string | null };

/** The "Contrato de sócio" row of the withdrawal page (partner-contract-link.md). Draws nothing when it does not apply. */
export function PartnerContractLinkRow({ withdrawal }: { withdrawal: Withdrawal }) {
  const canLink = useCanLinkPartnerContract();
  const canRead = useCan("partner_contract:read");
  const contract = partnerContractOf(withdrawal);
  const [dialog, setDialog] = useState<"link" | "unlink" | null>(null);

  if (!contract && !(canLink && isLinkable(withdrawal))) return null;

  const name = `${PARTNER_CONTRACT_LABEL} ${contract?.number ?? ""}`.trim();
  const value = contract ? (
    canRead ? (
      <TextLink href={partnerContractPath(contract.id)}>{name}</TextLink>
    ) : (
      name
    )
  ) : (
    "Nenhum"
  );
  const seller = withdrawal.producer_name ?? null;

  return (
    <>
      <LabeledValue
        label={PARTNER_CONTRACT_LABEL}
        value={
          <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <span>{value}</span>
            {canLink ? (
              contract ? (
                <>
                  <Button type="button" variant="link" className="h-auto p-0" onClick={() => setDialog("link")}>
                    Trocar
                  </Button>
                  <Button type="button" variant="link" className="h-auto p-0" onClick={() => setDialog("unlink")}>
                    Desligar
                  </Button>
                </>
              ) : (
                <Button type="button" variant="link" className="h-auto p-0" onClick={() => setDialog("link")}>
                  Ligar a contrato de sócio
                </Button>
              )
            ) : null}
          </span>
        }
      />
      <PartnerContractLinkDialog
        open={dialog === "link"}
        onOpenChange={(open) => setDialog(open ? "link" : null)}
        withdrawalId={withdrawal.id}
        prefill={{ socio: withdrawal.producer_id, produto: withdrawal.product_id, sellerName: withdrawal.producer_name, productName: withdrawal.product_name }}
      />
      {contract ? (
        <UnlinkPartnerContractDialog
          open={dialog === "unlink"}
          onOpenChange={(open) => setDialog(open ? "unlink" : null)}
          withdrawalId={withdrawal.id}
          number={contract.number}
          sellerName={seller}
          partnerContractId={contract.id}
        />
      ) : null}
    </>
  );
}
