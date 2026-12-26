"use client";

import { useQueryClient } from "@tanstack/react-query";
import type { Ref } from "react";

import { RecordFiles, type AskBeforeClosing } from "@/components/shared/record-files";

import { purchaseRequestKeys } from "../api/keys";
import {
  fetchQuoteFile,
  refreshQuoteFiles,
  rereadQuoteFiles,
  sendQuoteFile,
  useQuoteFiles,
  useRemoveQuoteFile,
  type QuotePath,
} from "../api/quote-files";

const QUOTE_FILES_LIMIT = 5;

const TEXTS = {
  full: "Esta cotação já tem 5 arquivos.",
  alreadyThere: "Este arquivo já estava na cotação.",
  leaving: "O envio para. Para continuar, abra esta cotação de novo e escolha o mesmo arquivo.",
  none: "Nenhum arquivo.",
};

const NO_NAME = "—";

export function QuoteFiles({ closeRef, ...quote }: QuotePath & { closeRef?: Ref<AskBeforeClosing> }) {
  const queryClient = useQueryClient();
  const { data, isPending, error, refetch } = useQuoteFiles(quote);
  const removal = useRemoveQuoteFile(quote);
  return (
    <RecordFiles
      heading="h3"
      canWork={data?.meta.can_send ?? false}
      closeRef={closeRef}
      source={{
        purpose: "procurement_quote_file",
        limit: QUOTE_FILES_LIMIT,
        texts: TEXTS,
        files: {
          data: data?.data.flatMap(({ details, ...file }) =>
            details ? [{ ...file, ...details, sentBy: details.uploaded_by_name ?? NO_NAME }] : [],
          ),
          isPending,
          error,
          refetch,
        },
        previewKey: (fileId) => purchaseRequestKeys.quoteFilePreview(quote.quoteId, fileId),
        send: (file, options) => sendQuoteFile(quote, file, options),
        fetch: (fileId, options) => fetchQuoteFile(quote, fileId, options),
        remove: removal.mutateAsync,
        refresh: () => refreshQuoteFiles(queryClient, quote),
        reread: () => rereadQuoteFiles(queryClient, quote),
      }}
    />
  );
}
