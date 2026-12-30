import { ADDRESS_LABELS } from "@/components/shared/address-fields";
import { Document } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { formatCount } from "@/lib/formatters";
import { stateLabel } from "@/lib/states";
import { maskCep } from "@/lib/masks";
import type { FiscalProfile } from "@/lib/records/fiscal-profile";

import { PAYMENT_MEANS_LABELS, TAX_REGIME_LABELS, asPaymentMeans, asTaxRegime } from "../lib/labels";
import { EXHAUSTED_NEXT_NUMBER, NUMBERING_TEXTS } from "../lib/numbering-texts";
import type { IssuerDocumentKind } from "../schemas/fiscal-profile-schema";
import { ISSUER_TEXTS } from "./issuer-form";

export const NEXT_NUMBER_LABELS = {
  homologation: "Próximo número em homologação",
  production: "Próximo número em produção",
} as const;

function nextNumber(next: number | null | undefined): string | null {
  if (next == null) return null;
  return next >= EXHAUSTED_NEXT_NUMBER ? NUMBERING_TEXTS.seriesExhausted : formatCount(next);
}

export function IssuerDetails({
  profile,
  documentKind,
}: {
  profile: FiscalProfile;
  documentKind: IssuerDocumentKind;
}) {
  const { address } = profile;
  const regime = asTaxRegime(profile.tax_regime);
  const means = asPaymentMeans(profile.payment_means);
  return (
    <LabeledValueList>
      <LabeledValue
        label={documentKind === "cnpj" ? "CNPJ do emitente" : "CPF do emitente"}
        value={<Document value={profile.document} />}
      />
      <LabeledValue
        label={documentKind === "cnpj" ? ISSUER_TEXTS.legalNameCnpj : ISSUER_TEXTS.legalNameCpf}
        value={profile.legal_name}
      />
      <LabeledValue label={ISSUER_TEXTS.tradeName} value={profile.trade_name} />
      <LabeledValue label={ISSUER_TEXTS.stateRegistration} value={profile.state_registration} />
      <LabeledValue label={ISSUER_TEXTS.taxRegime} value={regime ? TAX_REGIME_LABELS[regime] : null} />
      <LabeledValue label={ISSUER_TEXTS.paymentMeans} value={means ? PAYMENT_MEANS_LABELS[means] : null} />
      <LabeledValue
        label={ADDRESS_LABELS.zip}
        value={<span className="tabular-nums">{maskCep(address.zip)}</span>}
      />
      <LabeledValue label={ADDRESS_LABELS.street} value={address.street} />
      <LabeledValue label={ADDRESS_LABELS.number} value={address.number} />
      <LabeledValue label={ADDRESS_LABELS.complement} value={address.complement} />
      <LabeledValue label={ADDRESS_LABELS.district} value={address.district} />
      <LabeledValue label={ADDRESS_LABELS.state} value={stateLabel(address.state)} />
      <LabeledValue label={ADDRESS_LABELS.city} value={address.city} />
      <LabeledValue label={NUMBERING_TEXTS.series} value={profile.series == null ? null : String(profile.series)} />
      <LabeledValue label={NEXT_NUMBER_LABELS.homologation} value={nextNumber(profile.next_number)} />
      <LabeledValue label={NEXT_NUMBER_LABELS.production} value={nextNumber(profile.next_production_number)} />
    </LabeledValueList>
  );
}
