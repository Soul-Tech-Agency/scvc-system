"use client";

import Link from "next/link";
import type { ReactNode } from "react";

import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { FISCAL_PROFILE_PATH } from "@/lib/routes";

export type InvoiceBuyer = { id: string | null; name: string | null };

export type RefusalLinkRenderer = (href: string, text: string) => ReactNode;

export type InvoiceRefusalFix = (code: string, message: string) => ReactNode;

export const REFUSAL_FIX_TEXTS = {
  openProfile: "Abrir o perfil fiscal",
  askProfile: "Peça a um dono da companhia para completar o perfil fiscal ou enviar um novo certificado.",
  askSeries: "Peça a um dono da companhia para mudar a série no perfil fiscal.",
  askRecipient: "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador.",
  informNcm: "Informar o NCM do produto",
  askNcm: "Peça a quem cuida dos dados fiscais para informar o NCM do produto.",
  openRules: "Abrir as regras fiscais",
  taxDataPending: "Enquanto os impostos não forem definidos com o contador, nenhuma nota pode ser emitida.",
  askAccountant: "Fale com o seu contador.",
  askWhoFixes: "Peça a quem cuida desse cadastro para corrigir.",
} as const;

export function completeBuyerText(name: string | null): string {
  return `Completar o cadastro de ${name ?? "comprador"}`;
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

  return (code: string, message: string): ReactNode => {
    switch (code) {
      case "fiscal_profile_incomplete":
        return isOwner ? profileLink() : line(REFUSAL_FIX_TEXTS.askProfile);
      case "series_exhausted":
        return isOwner ? profileLink() : line(REFUSAL_FIX_TEXTS.askSeries);
      case "recipient_incomplete":
        return buyerLink ?? line(REFUSAL_FIX_TEXTS.askRecipient);
      case "product_without_ncm":
        return canFixProductTax
          ? renderLink("/fiscal/produtos", REFUSAL_FIX_TEXTS.informNcm)
          : line(REFUSAL_FIX_TEXTS.askNcm);
      case "tax_rule_missing":
        return rulesLink;
      case "nfe_data_pending":
        return line(REFUSAL_FIX_TEXTS.taxDataPending);
      case "nfe_not_buildable":
        return notBuildable(message);
      default:
        return null;
    }
  };
}
