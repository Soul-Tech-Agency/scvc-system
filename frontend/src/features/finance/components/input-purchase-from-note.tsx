"use client";

import { useQuery } from "@tanstack/react-query";
import { parseAsString, useQueryState } from "nuqs";
import { useEffect, useState } from "react";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";

import { inputPurchaseDraftQueryOptions } from "../api/input-purchases";
import { isForbidden } from "../lib/page-errors";
import { OPERATION_PATHS } from "../lib/paths";
import { NOTE_HAS_PURCHASE } from "../lib/purchase-from-note";
import { INPUT_PURCHASE_FORM_TEXTS, InputPurchaseForm } from "./input-purchase-form";
import { NoteNotOpened } from "./purchase-note-notices";

const TEXTS = {
  usedNote:
    "Esta nota já tem uma compra, por isso não abre outra. Se for uma compra diferente, abra uma em branco: a que já existe não muda.",
  blank: "Registrar uma compra em branco",
};

function OpenedNote({ noteId }: { noteId: string }) {
  const [partner, setPartner] = useQueryState("parceiro", parseAsString);
  const [newPartner] = useState(partner);
  const canReadPurchases = useCan("input_purchase:read");
  const note = useQuery({
    ...inputPurchaseDraftQueryOptions(noteId),
    retry: false,
    staleTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });

  useEffect(() => {
    if (partner !== null) void setPartner(null);
  }, [partner, setPartner]);

  if (note.isFetchedAfterMount && note.isSuccess) return <InputPurchaseForm opening={{ draft: note.data, newPartner }} />;
  if (isForbidden(note.error)) return <ForbiddenState />;
  const used = isApiError(note.error) && note.error.code === NOTE_HAS_PURCHASE;
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={INPUT_PURCHASE_FORM_TEXTS.title}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: "Compras de insumos", href: canReadPurchases ? OPERATION_PATHS.inputPurchases : undefined }]}
            current={INPUT_PURCHASE_FORM_TEXTS.breadcrumb}
          />
        }
      />
      {note.isFetchedAfterMount ? (
        <NoteNotOpened
          noteId={noteId}
          error={note.error}
          message={used ? TEXTS.usedNote : undefined}
          reading={note.isFetching}
          otherWay={used ? { href: OPERATION_PATHS.newInputPurchase, label: TEXTS.blank } : null}
          focused
          onRetry={() => void note.refetch()}
        />
      ) : (
        <LoadingState rows={5} />
      )}
    </div>
  );
}

export function InputPurchaseFromNotePage({ noteId }: { noteId: string }) {
  const canCreate = useCan("input_purchase:create");
  const canReadNotes = useCan("invoice:read");
  const companyId = useActiveCompany()?.company.id;
  return canCreate && canReadNotes ? <OpenedNote key={`${companyId}-${noteId}`} noteId={noteId} /> : <ForbiddenState />;
}
