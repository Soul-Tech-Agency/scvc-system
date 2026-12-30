"use client";

import { CheckCircle2, Hourglass, XCircle } from "lucide-react";

import { DownloadButton } from "@/components/shared/download-button";
import { StatusBadge } from "@/components/shared/status-badge";
import { formatDateTime } from "@/lib/formatters";
import type { Invoice } from "@/lib/records/invoices";

import { downloadCorrectionFile } from "../api/invoices";
import { correctionsOf, type InvoiceCorrection } from "../lib/invoice-corrections";
import { CORRECT_TEXTS } from "./correct-invoice-dialog";
import { SectionHeading } from "./page-parts";

function CorrectionBadge({ letter }: { letter: InvoiceCorrection }) {
  switch (letter.status) {
    case "registered":
      return <StatusBadge variant="success" icon={CheckCircle2} label="Registrada" />;
    case "rejected":
      return <StatusBadge variant="destructive" icon={XCircle} label="Recusada pela SEFAZ" />;
    case "sending":
      return <StatusBadge variant="info" icon={Hourglass} label="Enviando à SEFAZ" />;
    default:
      return <span>{letter.status}</span>;
  }
}

export function InvoiceCorrections({ invoice }: { invoice: Invoice }) {
  const letters = correctionsOf(invoice);
  if (letters.length === 0) return null;
  return (
    <section aria-labelledby="cartas-de-correcao" className="flex flex-col gap-4">
      <SectionHeading id="cartas-de-correcao">Cartas de correção</SectionHeading>
      <ul aria-labelledby="cartas-de-correcao" className="flex flex-col divide-y surface">
        {letters.map((letter) => (
          <li key={letter.id} className="flex flex-col gap-2 p-3 text-sm">
            <span className="flex flex-wrap items-center gap-2">
              <span className="font-medium tabular-nums">{`Carta ${letter.sequence}`}</span>
              <CorrectionBadge letter={letter} />
              {letter.status === "registered" ? <span>{letter.in_force ? "em vigor" : "substituída"}</span> : null}
            </span>
            <p className="wrap-anywhere">{letter.text}</p>
            <p className="text-muted-foreground">
              {`Enviada em ${formatDateTime(letter.sent_at)}${letter.sent_by_name ? ` por ${letter.sent_by_name}` : ""}.`}
              {letter.protocol ? ` Protocolo ${letter.protocol}.` : null}
            </p>
            {letter.status === "sending" ? <p>{letter.late ? CORRECT_TEXTS.late : CORRECT_TEXTS.gateway}</p> : null}
            {letter.status === "rejected" ? (
              <p className="wrap-anywhere">{`${letter.code} · ${letter.message}`}</p>
            ) : null}
            {letter.status === "registered" ? (
              <div className="flex sm:self-start">
                <DownloadButton
                  fetchFile={() => downloadCorrectionFile(invoice, letter.sequence)}
                  className="max-md:w-full"
                >
                  {`Baixar XML da carta ${letter.sequence}`}
                </DownloadButton>
              </div>
            ) : null}
          </li>
        ))}
      </ul>
    </section>
  );
}
