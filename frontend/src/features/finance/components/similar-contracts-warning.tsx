"use client";

import { useQuery } from "@tanstack/react-query";

import { WarningNote } from "@/components/shared/warning-note";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";

import { contractListQueryOptions, type Contract } from "../api/contracts";
import { NO_NUMBER_TEXT } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL, REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { contractPath } from "../lib/paths";
import { sacks } from "./contract-parts";
import { OtherTabLink } from "./purchase-above-balance";

const SHOWN = 3;

function ContractLine({ contract }: { contract: Contract }) {
  return (
    <>
      <OtherTabLink href={contractPath(contract.id)}>{contract.number ?? NO_NUMBER_TEXT}</OtherTabLink>
      {`, ${contract.quantity === null ? formatMoney(contract.agreed_value) : sacks(contract.quantity)}`}
    </>
  );
}

export function SimilarContractsWarning({ partnerId, productId }: { partnerId: string | null; productId: string | null }) {
  const canReadContracts = useCan("contract:read");
  const contracts = useQuery({
    ...contractListQueryOptions({
      kind: "purchase",
      status: "open",
      partner_id: partnerId ?? "",
      product_id: productId ?? "",
      per_page: SHOWN,
    }),
    enabled: canReadContracts && partnerId !== null && productId !== null,
    retry: false,
  });
  const found = contracts.data?.data ?? [];
  const [first] = found;
  const hidden = (contracts.data?.meta.total ?? 0) - found.length;
  const partner = first?.partner_name ?? REMOVED_PARTNER_LABEL;
  const product = first?.product_name ?? REMOVED_PRODUCT_LABEL;
  return (
    <div role="status" className="tabular-nums empty:hidden">
      {!first ? null : found.length === 1 ? (
        <WarningNote>
          {`${partner} já tem contrato aberto de ${product}: `}
          <ContractLine contract={first} />. Confira se não é o mesmo.
        </WarningNote>
      ) : (
        <WarningNote>
          <span className="flex flex-col">
            <span>{`${partner} já tem contratos abertos de ${product}:`}</span>
            {found.map((contract) => (
              <span key={contract.id}>
                <ContractLine contract={contract} />
              </span>
            ))}
            {hidden > 0 ? <span>{`e mais ${hidden}`}</span> : null}
            <span>Confira se não é um deles.</span>
          </span>
        </WarningNote>
      )}
    </div>
  );
}
