"use client";

import { useQuery } from "@tanstack/react-query";
import Link from "next/link";
import type { ReactNode } from "react";

import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { ticketFreightQueryOptions } from "@/lib/records/freights";
import { FISCAL_PROFILE_PATH } from "@/lib/routes";

export type InvoiceBuyer = { id: string | null; name: string | null; ticketId: string | null };

export type RefusalLinkRenderer = (href: string, text: string) => ReactNode;

export type InvoiceRefusalFix = (code: string, message: string) => ReactNode;

export const REFUSAL_FIX_TEXTS = {
  openProfile: "Abrir o perfil fiscal",
  askProfile: "Peça a um dono da companhia para completar o perfil fiscal ou enviar um novo certificado.",
  askSeries: "Peça a um dono da companhia para mudar a série no perfil fiscal.",
  askRecipient: "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador.",
  askCarrier: "Peça a quem cadastra parceiros para completar o CPF/CNPJ do transportador.",
  informNcm: "Informar o NCM do produto",
  askNcm: "Peça a quem cuida dos dados fiscais para informar o NCM do produto.",
  openRules: "Abrir as regras fiscais",
  askFillProfile: "Peça a um dono da companhia para preencher o perfil fiscal.",
  askAccountant: "Fale com o seu contador.",
  askWhoFixes: "Peça a quem cuida desse cadastro para corrigir.",
} as const;

export const NFE_DATA_PENDING = "nfe_data_pending";

export function nfeDataPendingLines(message: string): string[] {
  return message
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

export function RefusalMessage({ code, message }: { code: string; message: string }) {
  if (code !== NFE_DATA_PENDING) return <p>{message}</p>;
  return (
    <ul className="flex list-disc flex-col gap-1 pl-5">
      {nfeDataPendingLines(message).map((line, index) => (
        <li key={index}>{line}</li>
      ))}
    </ul>
  );
}

export function completeBuyerText(name: string | null): string {
  return `Completar o cadastro de ${name ?? "comprador"}`;
}

export function completeCarrierText(name: string | null): string {
  return `Completar o cadastro de ${name ?? "transportador"}`;
}

function CarrierFix({
  ticketId,
  renderLink,
}: {
  ticketId: string | null;
  renderLink: RefusalLinkRenderer;
}) {
  const canFixPartner = useCan("partner:update");
  const canReadFreight = useCan("freight:read");
  const enabled = canFixPartner && canReadFreight && ticketId !== null;
  const freight = useQuery({ ...ticketFreightQueryOptions(ticketId ?? ""), enabled, retry: false });
  const line = <p>{REFUSAL_FIX_TEXTS.askCarrier}</p>;
  if (!enabled) return line;
  if (freight.isPending) return null;
  if (!freight.data) return line;
  return renderLink(`/parceiros/${freight.data.carrier_id}`, completeCarrierText(freight.data.carrier_name));
}

function defaultLink(href: string, text: string): ReactNode {
  return (
    <Link href={href} className="font-medium">
      {text}
    </Link>
  );
}

export function useInvoiceRefusalFix(
  buyer: InvoiceBuyer | null,
  renderLink: RefusalLinkRenderer = defaultLink,
): InvoiceRefusalFix {
  const isOwner = useIsOwner();
  const canFixPartner = useCan("partner:update");
  const canFixProductTax = useCan("product_tax:update");
  const canReadRules = useCan("tax_rule:read");

  const line = (text: string) => <p>{text}</p>;
  const buyerLink =
    canFixPartner && buyer?.id ? renderLink(`/parceiros/${buyer.id}`, completeBuyerText(buyer.name)) : null;
  const rulesLink = canReadRules ? renderLink("/fiscal/regras", REFUSAL_FIX_TEXTS.openRules) : null;
  const profileLink = () => renderLink(FISCAL_PROFILE_PATH, REFUSAL_FIX_TEXTS.openProfile);

  const notBuildable = (message: string): ReactNode => {
    if (message.includes("MEI")) return line(REFUSAL_FIX_TEXTS.askAccountant);
    if (!message.includes("passa de") || message.includes("informações adicionais")) return null;
    if (message.includes("cliente") && buyerLink) return buyerLink;
    if (message.includes("natureza da operação") && rulesLink) return rulesLink;
    return line(REFUSAL_FIX_TEXTS.askWhoFixes);
  };

  const dataPending = (message: string): ReactNode => {
    const lines = nfeDataPendingLines(message);
    const rules = lines.some((text) => text.includes("Regras fiscais")) ? rulesLink : null;
    const profile = lines.some((text) => text.includes("Perfil fiscal"))
      ? isOwner
        ? profileLink()
        : line(REFUSAL_FIX_TEXTS.askFillProfile)
      : null;
    if (!rules && !profile) return null;
    return (
      <>
        {rules}
        {profile}
      </>
    );
  };

  return function fixFor(code: string, message: string): ReactNode {
    switch (code) {
      case "fiscal_profile_incomplete":
        return isOwner ? profileLink() : line(REFUSAL_FIX_TEXTS.askProfile);
      case "series_exhausted":
        return isOwner ? profileLink() : line(REFUSAL_FIX_TEXTS.askSeries);
      case "recipient_incomplete":
        return buyerLink ?? line(REFUSAL_FIX_TEXTS.askRecipient);
      case "carrier_incomplete":
        return message.includes("mais de um CNPJ") ? null : <CarrierFix ticketId={buyer?.ticketId ?? null} renderLink={renderLink} />;
      case "product_without_ncm":
        return canFixProductTax
          ? renderLink("/fiscal/produtos", REFUSAL_FIX_TEXTS.informNcm)
          : line(REFUSAL_FIX_TEXTS.askNcm);
      case "tax_rule_missing":
        return rulesLink;
      case NFE_DATA_PENDING:
        return dataPending(message);
      case "nfe_not_buildable":
        return notBuildable(message);
      default:
        return null;
    }
  };
}
