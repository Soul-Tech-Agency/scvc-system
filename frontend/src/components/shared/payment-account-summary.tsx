"use client";

import {
  Banknote,
  Barcode,
  Check,
  Copy,
  Landmark,
  PenLine,
  QrCode,
  Star,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";

import { COPIED_LABEL, COPY_LABEL } from "@/components/shared/access-key";
import { Document, Phone } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { maskDocument } from "@/lib/masks";
import {
  bankAccountKindLabel,
  paymentMethodLabel,
  pixKeyTypeLabel,
} from "@/lib/payment-accounts";
import { cn } from "@/lib/utils";

export const PRIMARY_ACCOUNT_LABEL = "Principal";
const COPIED_MS = 3_000;

const METHOD_ICONS: Readonly<Record<string, LucideIcon>> = {
  pix: QrCode,
  bank_account: Landmark,
  boleto: Barcode,
  check: PenLine,
  cash: Banknote,
};

export const PAYMENT_ACCOUNT_LABELS = {
  keyType: "Tipo da chave",
  key: "Chave",
  bank: "Banco",
  branch: "Agência",
  number: "Conta",
  holder: "Titular",
  notes: "Observações",
};

export const PAYMENT_ACCOUNT_COPY = {
  key: { name: "chave PIX", status: "Chave PIX copiada." },
  branch: { name: "agência", status: "Agência copiada." },
  number: { name: "número da conta", status: "Número da conta copiado." },
};

export type PaymentAccountSummaryAccount = {
  method: string;
  pix: { key_type: string; key: string } | null;
  bank_account: { bank_code: string; branch: string; number: string; kind: string } | null;
  holder: { name: string; document: string } | null;
  notes: string | null;
  primary?: boolean;
};

export type PaymentAccountSummaryProps = {
  account: PaymentAccountSummaryAccount;
  partnerName: string;
  action?: ReactNode;
  className?: string;
};

export function holderText(
  holder: PaymentAccountSummaryAccount["holder"],
  partnerName: string,
): string {
  if (!holder) return `O próprio ${partnerName}`;
  return `${holder.name} · ${maskDocument(holder.document)}`;
}

function CopyButton({ value, name, status }: { value: string; name: string; status: string }) {
  const [copied, setCopied] = useState(false);
  const [message, setMessage] = useState("");

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), COPIED_MS);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    setMessage("");
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      setMessage(status);
    } catch {
      setCopied(false);
    }
  };

  const label = copied ? COPIED_LABEL : COPY_LABEL;

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        aria-label={`${label} ${name}`}
        onClick={() => void copy()}
        className="max-md:h-11 max-md:w-full"
      >
        {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
        {label}
      </Button>
      <span role="status" className="sr-only">
        {message}
      </span>
    </>
  );
}

function PixKey({ keyType, value }: { keyType: string; value: string }) {
  if (keyType === "document") return <Document value={value} className="select-all" />;
  if (keyType === "phone") return <Phone value={value} className="select-all" />;
  if (keyType === "email") return <span className="break-all select-all">{value.toLowerCase()}</span>;
  return <span className="font-mono break-all select-all">{value}</span>;
}

export function PaymentAccountSummary({
  account,
  partnerName,
  action,
  className,
}: PaymentAccountSummaryProps) {
  const Icon = METHOD_ICONS[account.method];
  const { pix, bank_account: bank } = account;

  return (
    <div className={cn("flex flex-col gap-3", className)}>
      <div className="flex items-start justify-between gap-2">
        <p className="flex min-h-8 flex-wrap items-center gap-2 font-medium">
          {account.primary ? (
            <StatusBadge variant="default" icon={Star} label={PRIMARY_ACCOUNT_LABEL} />
          ) : null}
          <span className="inline-flex items-center gap-1.5">
            {Icon ? <Icon aria-hidden="true" className="size-4 text-muted-foreground" /> : null}
            {paymentMethodLabel(account.method)}
          </span>
        </p>
        {action}
      </div>
      <LabeledValueList>
        {account.method === "pix" && pix ? (
          <>
            <LabeledValue label={PAYMENT_ACCOUNT_LABELS.keyType} value={pixKeyTypeLabel(pix.key_type)} />
            <LabeledValue
              label={PAYMENT_ACCOUNT_LABELS.key}
              value={<PixKey keyType={pix.key_type} value={pix.key} />}
              action={
                <CopyButton
                  value={pix.key}
                  name={PAYMENT_ACCOUNT_COPY.key.name}
                  status={PAYMENT_ACCOUNT_COPY.key.status}
                />
              }
            />
          </>
        ) : null}
        {account.method === "bank_account" && bank ? (
          <>
            <LabeledValue
              label={PAYMENT_ACCOUNT_LABELS.bank}
              value={
                <span className="tabular-nums">{`${bank.bank_code} · ${bankAccountKindLabel(bank.kind)}`}</span>
              }
            />
            <LabeledValue
              label={PAYMENT_ACCOUNT_LABELS.branch}
              value={<span className="tabular-nums select-all">{bank.branch}</span>}
              action={
                <CopyButton
                  value={bank.branch}
                  name={PAYMENT_ACCOUNT_COPY.branch.name}
                  status={PAYMENT_ACCOUNT_COPY.branch.status}
                />
              }
            />
            <LabeledValue
              label={PAYMENT_ACCOUNT_LABELS.number}
              value={<span className="tabular-nums select-all">{bank.number}</span>}
              action={
                <CopyButton
                  value={bank.number}
                  name={PAYMENT_ACCOUNT_COPY.number.name}
                  status={PAYMENT_ACCOUNT_COPY.number.status}
                />
              }
            />
          </>
        ) : null}
        <LabeledValue
          label={PAYMENT_ACCOUNT_LABELS.holder}
          value={holderText(account.holder, partnerName)}
        />
        <LabeledValue label={PAYMENT_ACCOUNT_LABELS.notes} value={account.notes} />
      </LabeledValueList>
    </div>
  );
}
