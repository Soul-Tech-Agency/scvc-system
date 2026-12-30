import { CircleCheck, Info, TriangleAlert, type LucideIcon } from "lucide-react";

import type { StatusBadgeVariant } from "@/components/shared/status-badge";
import { formatQuantity } from "@/lib/units";

import type { TotalsBasis, TotalsFigure, TotalsGroup, TotalsProduct } from "../api/contracts-totals";

export const TOTALS_TEXTS = {
  title: "Totais dos contratos",
  helper:
    "Soma de todos os contratos do filtro, com ou sem ligação entre eles. A cobertura de cada contrato, por ligações, está na coluna «Cobertura».",
  farmHelper: "Soma dos contratos de venda do filtro. A posição da safra mostra o que falta vender.",
  positionLink: "Ver posição da safra",
  none: "Nenhum contrato",
  noneClosed: "Nenhum contrato encerrado",
  noOpen: "Nenhum contrato aberto.",
  error: "Não foi possível carregar os totais.",
  show: "Ver totais",
  hide: "Ocultar totais",
  showLabel: "Ver totais dos contratos",
  hideLabel: "Ocultar totais dos contratos",
  retry: "Tentar de novo",
  loading: "Carregando os totais dos contratos",
  contracted: "Contratado",
  toMove: "A entregar / a receber",
  farmToMove: "A entregar nas vendas",
  inReais: "Em R$",
  sale: "Venda",
  purchase: "Compra",
  farmSale: "Contratos de venda",
  situation: "Situação",
  toDeliver: "a entregar",
  toReceive: "a receber",
  partial: "parcial",
  notCounted: "Sem contar contratos por valor.",
  onlySacks: "Só em sacas",
  onlySacksPhone: "A situação é só em sacas.",
  closed: "Encerrados",
  closedHelper: "Não entram na situação.",
  partialNote:
    "R$ parcial: conta só as sacas que já têm preço. O que está «sem preço» fica de fora das duas pontas e muda quando o preço é fixado.",
  grossNote: "Os valores são brutos: sem Funrural, frete, secagem nem comissões.",
  closedLine: "Os contratos encerrados aparecem em «Situação: Todos» ou «Situação: Encerrados».",
  kindFilter: "Situação indisponível com o filtro de tipo",
  closedOnly: "Situação indisponível: o filtro mostra só contratos encerrados.",
} as const;

export const REMOVED_HARVEST_LABEL = "Safra removida";
export const REMOVED_PRODUCT_LABEL = "Produto removido";

export function isRemovedName(name: string | null | undefined): boolean {
  return (name ?? "").trim() === "";
}

export function harvestLabel(name: string | null | undefined): string {
  return isRemovedName(name) ? REMOVED_HARVEST_LABEL : (name ?? "");
}

export function productLabel(name: string | null | undefined): string {
  return isRemovedName(name) ? REMOVED_PRODUCT_LABEL : (name ?? "");
}

export function unpricedText(figure: TotalsFigure): string {
  return `${formatQuantity(figure.unpriced_quantity, "sc")} sem preço`;
}

export function isPartial(figure: TotalsFigure): boolean {
  return figure.unpriced_quantity > 0;
}

export type SituationCase = {
  label: string;
  variant: StatusBadgeVariant;
  icon: LucideIcon;
  detail: string | null;
};

export function contractedSituation(basis: TotalsBasis): SituationCase {
  const amount = formatQuantity(basis.difference, "sc");
  if (basis.direction === "sale_over") {
    return { label: "Mais venda do que compra", variant: "warning", icon: TriangleAlert, detail: amount };
  }
  if (basis.direction === "purchase_over") {
    return { label: "Mais compra do que venda", variant: "info", icon: Info, detail: amount };
  }
  return { label: "Compra e venda equilibradas", variant: "success", icon: CircleCheck, detail: null };
}

export function toMoveSituation(basis: TotalsBasis): SituationCase {
  const amount = formatQuantity(basis.difference, "sc");
  if (basis.direction === "sale_over") {
    return { label: "Mais venda do que compra", variant: "warning", icon: TriangleAlert, detail: `faltam ${amount}` };
  }
  if (basis.direction === "purchase_over") {
    return { label: "Mais compra do que venda", variant: "info", icon: Info, detail: `${amount} sem venda` };
  }
  return { label: "Equilibrado", variant: "success", icon: CircleCheck, detail: null };
}

export function situationNote(product: Pick<TotalsProduct, "situation" | "situation_unavailable">): string | null {
  if (product.situation) return null;
  if (product.situation_unavailable === "kind_filter") return TOTALS_TEXTS.kindFilter;
  if (product.situation_unavailable === "closed_only") return TOTALS_TEXTS.closedOnly;
  return null;
}

export function hasOpenContracts(product: TotalsProduct): boolean {
  const { sale, purchase } = product.open;
  return (sale?.contracted.quantity ?? 0) > 0 || (purchase?.contracted.quantity ?? 0) > 0 || hasValueLeft(product);
}

export function hasValueLeft({ open: { sale, purchase } }: Pick<TotalsProduct, "open">): boolean {
  return (sale?.by_value.contracts ?? 0) > 0 || (purchase?.by_value.contracts ?? 0) > 0;
}

export function hasOpenSection(product: TotalsProduct): boolean {
  return product.open.sale !== null || product.open.purchase !== null;
}

export function hasClosedSection(product: TotalsProduct): boolean {
  return product.closed.sale !== null || product.closed.purchase !== null;
}

export function productAnyPartial(product: TotalsProduct): boolean {
  const figures: (TotalsFigure | null)[] = [
    product.open.sale?.contracted ?? null,
    product.open.sale?.to_move ?? null,
    product.open.purchase?.contracted ?? null,
    product.open.purchase?.to_move ?? null,
    product.closed.sale,
    product.closed.purchase,
  ];
  return figures.some((figure) => figure !== null && isPartial(figure));
}

export function productSummary(product: TotalsProduct, situationFirst = false): string {
  const parts: string[] = [];
  const situation = product.situation ? contractedSituation(product.situation.contracted).label : null;
  if (situationFirst && situation) parts.push(situation);
  const sale = product.open.sale ?? product.closed.sale;
  const purchase = product.open.purchase ?? product.closed.purchase;
  const quantityOf = (side: typeof sale | typeof purchase) =>
    side === null ? null : "contracted" in side ? side.contracted.quantity : side.quantity;
  const saleQuantity = quantityOf(sale);
  const purchaseQuantity = quantityOf(purchase);
  if (saleQuantity !== null) parts.push(`Venda ${formatQuantity(saleQuantity, "sc")}`);
  if (purchaseQuantity !== null) parts.push(`Compra ${formatQuantity(purchaseQuantity, "sc")}`);
  if (!situationFirst && situation) parts.push(situation);
  return parts.join(" · ");
}

const NO_OPEN_LINE = TOTALS_TEXTS.noOpen.replace(/\.$/, "");

function noOpenContracts(product: TotalsProduct, statusOpen: boolean): boolean {
  return statusOpen && hasOpenSection(product) && !hasOpenContracts(product);
}

export function productLine(product: TotalsProduct, statusOpen: boolean): string {
  return noOpenContracts(product, statusOpen) ? NO_OPEN_LINE : productSummary(product);
}

export function totalsSummary(
  groups: readonly TotalsGroup[],
  withProductName: boolean,
  situationFirst = false,
  statusOpen = false,
): string {
  const products = groups.flatMap((group) => group.products);
  if (products.length === 0) return "";
  if (products.length === 1 && groups.length === 1) {
    const [product] = products;
    if (noOpenContracts(product, statusOpen)) return NO_OPEN_LINE;
    const line = productSummary(product, situationFirst);
    return withProductName ? `${productLabel(product.product_name)}: ${line}` : line;
  }
  const productWord = products.length === 1 ? "produto" : "produtos";
  const harvestWord = groups.length === 1 ? "safra" : "safras";
  return `${products.length} ${productWord} em ${groups.length} ${harvestWord}`;
}
