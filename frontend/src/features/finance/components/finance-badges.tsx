import {
  ArrowDownToLine,
  ArrowLeftRight,
  ArrowUpFromLine,
  BadgeDollarSign,
  Ban,
  CalendarX2,
  CircleCheck,
  CircleDashed,
  CircleDot,
  CircleDotDashed,
  CircleHelp,
  CircleSlash,
  Clock,
  Coins,
  CreditCard,
  HandCoins,
  Info,
  Landmark,
  Lock,
  PencilLine,
  ShoppingCart,
  TriangleAlert,
  Truck,
  Undo2,
  UserRound,
  Wallet,
  type LucideIcon,
} from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";
import { formatQuantity } from "@/lib/units";

import {
  CONTRACT_KIND_TEXTS,
  CONTRACT_STATUS_TEXTS,
  TO_BE_FIXED_LABEL,
  kindOfContract,
} from "../lib/contracts";
import { COMPANY_WITHDRAWAL_STATUS_TEXTS } from "../lib/company-withdrawals";
import { byEncontro } from "../lib/encontro-texts";
import { ALLOCATION_STATUS_TEXTS, type AllocationStatus } from "../lib/sale-split";
import { SHAREHOLDER_TEXTS, shareholderCase } from "../lib/shareholder-exemption";
import { NOT_CHARGED_KIND_TEXTS, notChargedSeal, notChargedWordsOf } from "../lib/not-charged-texts";
import { WITHDRAWAL_WAIVER_TEXTS, grainToBuy } from "../lib/withdrawal-waiver";
import type { Withdrawal } from "../api/withdrawals";
import {
  FREIGHT_TERMS_TEXTS,
  SYSTEM_CATEGORY_LABEL,
  TITLE_KIND_TEXTS,
  accountKindLabel,
  categoryKindLabel,
  freightTermsTitle,
  isFreightTerms,
  type TitleKind,
} from "../lib/labels";

const ACCOUNT_KIND_ICONS: Readonly<Record<string, LucideIcon>> = {
  bank: Landmark,
  cash: Wallet,
  card: CreditCard,
};

export function AccountKindBadge({ kind }: { kind: string }) {
  return (
    <StatusBadge
      variant="outline"
      icon={ACCOUNT_KIND_ICONS[kind] ?? Landmark}
      label={accountKindLabel(kind)}
    />
  );
}

export function CategoryKindBadge({ kind }: { kind: string }) {
  return (
    <StatusBadge
      variant="outline"
      icon={kind === "income" ? ArrowDownToLine : ArrowUpFromLine}
      label={categoryKindLabel(kind)}
    />
  );
}

export function SystemCategoryBadge() {
  return <StatusBadge variant="secondary" icon={Lock} label={SYSTEM_CATEGORY_LABEL} />;
}

export function TitleKindBadge({ kind }: { kind: TitleKind }) {
  return (
    <StatusBadge
      variant="outline"
      icon={kind === "payable" ? HandCoins : Coins}
      label={TITLE_KIND_TEXTS[kind].badge}
    />
  );
}

export function TitleStatusBadge({
  offsetAmount = 0,
  ...props
}: Parameters<typeof StatusOfTitle>[0] & { offsetAmount?: number }) {
  if (props.offsetOnly || !offsetAmount) return <StatusOfTitle {...props} />;
  return (
    <>
      <StatusOfTitle {...props} />
      <span className="text-xs text-muted-foreground tabular-nums">{byEncontro(offsetAmount)}</span>
    </>
  );
}

function StatusOfTitle({
  status,
  kind,
  origin,
  offsetOnly = false,
}: {
  status: string;
  kind: TitleKind;
  origin?: string;
  offsetOnly?: boolean;
}) {
  if (status === "settled" && offsetOnly) {
    return <StatusBadge variant="success" icon={ArrowLeftRight} label="Compensada" />;
  }
  if (status === "settled") {
    return <StatusBadge variant="success" icon={CircleCheck} label={TITLE_KIND_TEXTS[kind].settled} />;
  }
  if (status === "partial") return <StatusBadge variant="info" icon={CircleDotDashed} label="Parcial" />;
  if (status === "not_charged") {
    return (
      <StatusBadge
        variant="secondary"
        icon={CircleSlash}
        label={NOT_CHARGED_KIND_TEXTS[notChargedWordsOf(kind, origin)].state}
      />
    );
  }
  if (status === "reversed") return <StatusBadge variant="secondary" icon={Undo2} label="Estornada" />;
  if (status === "open") return <StatusBadge variant="outline" icon={CircleDashed} label="Em aberto" />;
  return <StatusBadge variant="outline" icon={CircleHelp} label={status} />;
}

export function CommissionStatusBadge({ status }: { status: string }) {
  if (status === "pending") return <StatusBadge variant="warning" icon={Clock} label="Aguardando preço" />;
  if (status === "earned") return <StatusBadge variant="success" icon={CircleCheck} label="Ganha" />;
  if (status === "canceled") return <StatusBadge variant="outline" icon={Ban} label="Cancelada" />;
  if (status === "reverted") return <StatusBadge variant="secondary" icon={Undo2} label="Revertida" />;
  if (status === "reversed") return <StatusBadge variant="outline" icon={Undo2} label="Estornada" />;
  return <StatusBadge variant="outline" icon={CircleHelp} label={status} />;
}

export function BrokerDebitStatusBadge({ status }: { status: string }) {
  if (status === "waiting") return <StatusBadge variant="warning" icon={Clock} label="Para decidir" />;
  if (status === "confirmed") return <StatusBadge variant="success" icon={CircleCheck} label="Confirmada" />;
  if (status === "declined") return <StatusBadge variant="secondary" icon={CircleSlash} label="Recusada" />;
  if (status === "canceled") return <StatusBadge variant="outline" icon={Ban} label="Cancelada" />;
  return <StatusBadge variant="outline" icon={CircleHelp} label={status} />;
}

export function OverdueBadge() {
  return <StatusBadge variant="destructive" icon={CalendarX2} label="Vencida" />;
}

export const OFFSET_LABEL = "Compensado na troca";

export function OffsetBadge() {
  return <StatusBadge variant="secondary" icon={ArrowLeftRight} label={OFFSET_LABEL} />;
}

export function BarterProgressBadge({ remaining }: { remaining: number }) {
  return remaining > 0 ? (
    <StatusBadge variant="warning" icon={Clock} label={`Faltam ${formatQuantity(remaining, "sc")}`} />
  ) : (
    <StatusBadge variant="success" icon={CircleCheck} label="Troca quitada" />
  );
}

export function RevertedBadge() {
  return <StatusBadge variant="secondary" icon={Undo2} label="Desfeita" />;
}

export function DifferenceBadge({ amount }: { amount: number | null | undefined }) {
  if (!amount) return null;
  return <StatusBadge variant="outline" icon={TriangleAlert} label={`${formatMoney(amount)} a mais`} />;
}

export function TitleBadges({
  status,
  overdue,
  difference,
  kind,
  reverted = false,
  notChargedAmount = 0,
  origin,
  offsetOnly,
  offsetAmount,
}: {
  status: string;
  overdue: boolean;
  difference?: number | null;
  kind: TitleKind;
  reverted?: boolean;
  notChargedAmount?: number;
  origin?: string;
  offsetOnly?: boolean;
  offsetAmount?: number;
}) {
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      <TitleStatusBadge
        status={status}
        kind={kind}
        origin={origin}
        offsetOnly={offsetOnly}
        offsetAmount={offsetAmount}
      />
      {notChargedAmount > 0 && status !== "not_charged" ? (
        <StatusBadge
          variant="secondary"
          icon={CircleSlash}
          label={notChargedSeal(notChargedWordsOf(kind, origin), notChargedAmount)}
        />
      ) : null}
      <DifferenceBadge amount={difference} />
      {overdue ? <OverdueBadge /> : null}
      {reverted ? <RevertedBadge /> : null}
    </span>
  );
}

export function InputPurchaseStatusBadge({ status }: { status: string }) {
  if (status === "canceled") return <StatusBadge variant="outline" icon={Ban} label="Cancelada" />;
  if (status === "reverted") return <RevertedBadge />;
  return <StatusBadge variant="success" icon={CircleCheck} label="Registrada" />;
}

export function EmployeePaymentStatusBadge({ status }: { status: string }) {
  if (status === "canceled") return <StatusBadge variant="outline" icon={Ban} label="Cancelado" />;
  return <StatusBadge variant="success" icon={CircleCheck} label="Registrado" />;
}

export function FreightTermsBadge({ terms }: { terms: string }) {
  if (!isFreightTerms(terms)) return <StatusBadge variant="outline" icon={Truck} label={terms} />;
  return (
    <StatusBadge
      variant="outline"
      icon={Truck}
      label={FREIGHT_TERMS_TEXTS[terms].label}
      title={freightTermsTitle(terms)}
    />
  );
}

export const PARTIAL_MARGIN_TITLE = "A margem usa só a parte que já tem preço.";

export function ContractKindBadge({ kind }: { kind: string }) {
  const known = kindOfContract(kind);
  return (
    <StatusBadge
      variant="outline"
      icon={known === "sale" ? BadgeDollarSign : ShoppingCart}
      label={CONTRACT_KIND_TEXTS[known].badge}
    />
  );
}

export function ContractStatusBadge({ status }: { status: string }) {
  if (status === "closed") return <StatusBadge variant="secondary" icon={Lock} label={CONTRACT_STATUS_TEXTS.closed} />;
  return <StatusBadge variant="success" icon={CircleDot} label={CONTRACT_STATUS_TEXTS.open} />;
}

export function ToBeFixedBadge() {
  return <StatusBadge variant="info" icon={CircleHelp} label={TO_BE_FIXED_LABEL} />;
}

export function OverContractBadge({ label }: { label: string }) {
  return <StatusBadge variant="warning" icon={TriangleAlert} label={label} />;
}

const ALLOCATION_BADGES = {
  allocated: { variant: "success", icon: CircleCheck },
  partial: { variant: "warning", icon: TriangleAlert },
  none: { variant: "outline", icon: CircleDashed },
  reversed: { variant: "outline", icon: Undo2 },
  partly_reversed: { variant: "outline", icon: Undo2 },
} as const;

export function AllocationStatusBadge({ status }: { status: AllocationStatus }) {
  return <StatusBadge {...ALLOCATION_BADGES[status]} label={ALLOCATION_STATUS_TEXTS[status]} />;
}

export function PartialMarginBadge({ withTitle = false }: { withTitle?: boolean }) {
  return (
    <StatusBadge
      variant="warning"
      icon={TriangleAlert}
      label="Parcial"
      title={withTitle ? PARTIAL_MARGIN_TITLE : undefined}
    />
  );
}

export function UnpricedMarginBadge() {
  return <StatusBadge variant="info" icon={CircleHelp} label="Preço a fixar" />;
}

const PENDING_WORDS: Readonly<Record<"purchase" | "sale" | "withdrawal", string>> = {
  purchase: "Sem preço",
  sale: "Pendente",
  withdrawal: "Sem taxa",
};

const PRICED_WORDS: Readonly<Record<"purchase" | "sale" | "withdrawal", string>> = {
  purchase: "Precificada",
  sale: "Precificada",
  withdrawal: "Taxa definida",
};

export function commercialStatusLabel(status: string, record: "purchase" | "sale" | "withdrawal"): string {
  if (status === "pending") return PENDING_WORDS[record];
  if (status === "priced") return PRICED_WORDS[record];
  if (status === "canceled") return record === "withdrawal" ? "Não cobrada" : "Cancelada";
  if (status === "reverted") return "Desfeita";
  return status;
}

export const WITHHOLDING_STATUS_LABELS = {
  withheld: "Retido",
  canceled: "Cancelado",
  reverted: "Revertido",
};

export function WithholdingStatusBadge({ status, title }: { status: string; title?: string }) {
  if (status === "reverted") {
    return <StatusBadge variant="secondary" icon={Undo2} label={WITHHOLDING_STATUS_LABELS.reverted} title={title} />;
  }
  if (status === "canceled") {
    return <StatusBadge variant="outline" icon={Ban} label={WITHHOLDING_STATUS_LABELS.canceled} title={title} />;
  }
  return <StatusBadge variant="success" icon={CircleCheck} label={WITHHOLDING_STATUS_LABELS.withheld} />;
}

export function WithholdingDefaultBadge({ withheld }: { withheld: boolean }) {
  return withheld ? (
    <StatusBadge variant="outline" icon={CircleCheck} label="Retido" />
  ) : (
    <StatusBadge variant="outline" icon={CircleSlash} label="Não retido" />
  );
}

export function TaxActiveBadge({ active }: { active: boolean }) {
  return active ? (
    <StatusBadge variant="success" icon={CircleCheck} label="Ativo" />
  ) : (
    <StatusBadge variant="secondary" icon={CircleSlash} label="Inativo" />
  );
}

export function CommercialStatusBadge({
  status,
  record,
}: {
  status: string;
  record: "purchase" | "sale" | "withdrawal";
}) {
  if (status === "pending") return <StatusBadge variant="warning" icon={Clock} label={PENDING_WORDS[record]} />;
  if (status === "priced") return <StatusBadge variant="success" icon={CircleCheck} label={PRICED_WORDS[record]} />;
  if (status === "canceled") {
    return <StatusBadge variant="outline" icon={Ban} label={record === "withdrawal" ? "Não cobrada" : "Cancelada"} />;
  }
  if (status === "reverted") return <RevertedBadge />;
  return <StatusBadge variant="outline" icon={CircleDashed} label={status} />;
}

export function WithdrawalStatusBadge({ status }: { status: string }) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  return isFarm ? <InputPurchaseStatusBadge status={status} /> : <CommercialStatusBadge status={status} record="withdrawal" />;
}

export function CompanyWithdrawalStatusBadge({ status }: { status: string }) {
  if (status === "answered") return null;
  if (status === "waiting") {
    return <StatusBadge variant="warning" icon={TriangleAlert} label={COMPANY_WITHDRAWAL_STATUS_TEXTS.waiting} />;
  }
  if (status === "sold") {
    return <StatusBadge variant="outline" icon={BadgeDollarSign} label={COMPANY_WITHDRAWAL_STATUS_TEXTS.sold} />;
  }
  if (status === "undone") return <RevertedBadge />;
  return <StatusBadge variant="outline" icon={CircleDashed} label={status} />;
}

export function ShareholderBadge({ withdrawal }: { withdrawal: Pick<Withdrawal, "fee_exemption" | "charge"> }) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const kind = shareholderCase(withdrawal);
  if (isFarm || kind === null) return null;
  return kind === "manual" ? (
    <StatusBadge variant="outline" icon={PencilLine} label={SHAREHOLDER_TEXTS.manualBadge} />
  ) : (
    <StatusBadge variant="outline" icon={UserRound} label={SHAREHOLDER_TEXTS.feeFreeBadge} />
  );
}

export function GrainToBuyBadge({
  withdrawal,
}: {
  withdrawal: Pick<Withdrawal, "status" | "quantity" | "uncovered_quantity">;
}) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const label = isFarm ? WITHDRAWAL_WAIVER_TEXTS.beyondBalance : WITHDRAWAL_WAIVER_TEXTS.toBuy;
  return grainToBuy(withdrawal) === withdrawal.quantity ? (
    <StatusBadge variant="outline" icon={Info} label={label} />
  ) : null;
}
