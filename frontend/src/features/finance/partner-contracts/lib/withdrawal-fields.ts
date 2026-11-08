// `partner_contract` and `partner_contract_linkable` are not in the generated schema yet (ADR 0019 Decision 3).
// They are read defensively from the withdrawal the API sends.

export type LinkedPartnerContract = { id: string; number: string; label: string };

type WithAddition = {
  partner_contract?: LinkedPartnerContract | null;
  partner_contract_linkable?: boolean | null;
};

export function partnerContractOf(withdrawal: object): LinkedPartnerContract | null {
  return (withdrawal as WithAddition).partner_contract ?? null;
}

export function isLinkable(withdrawal: object): boolean {
  return (withdrawal as WithAddition).partner_contract_linkable === true;
}
