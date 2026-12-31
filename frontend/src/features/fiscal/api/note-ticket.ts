import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { ApiError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";
import {
  fetchInvoices,
  invoiceKeys,
  type Invoice,
  type InvoiceListParams,
  type InvoicePage,
} from "@/lib/records/invoices";
import { partnerQueryOptions } from "@/lib/records/partners";

import { canHaveTicket } from "../lib/invoice-view";
import { isNotFound } from "../lib/page-errors";
import { invoiceQueryOptions, type DetailedInvoice } from "./invoices";
import { CHOICES_PER_PAGE, usePartnerFirst } from "./partner-first";

export const CHOOSE_ENTRY_TICKET = "Escolha um ticket de entrada.";

const ofTicket = (ticketId: string): InvoiceListParams => ({ ticket_id: ticketId, per_page: 1 });

export function useTieTicket() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ note, ticketId }: { note: Invoice; ticketId: string | null }) => {
      const params = { path: { id: note.id } };
      if (ticketId === null) {
        await api.DELETE("/invoices/{id}/ticket", { params });
        return null;
      }
      try {
        return dataOf(await api.PUT("/invoices/{id}/ticket", { params, body: { ticket_id: ticketId } })).data;
      } catch (error) {
        if (!isNotFound(error)) throw error;
        await queryClient.fetchQuery({ ...invoiceQueryOptions(note.id), staleTime: 0 });
        throw new ApiError({ status: 404, code: "not_found", message: CHOOSE_ENTRY_TICKET, field: "ticket_id" });
      }
    },
    onSuccess: (ticket, { note }) => {
      queryClient.setQueryData<DetailedInvoice>(invoiceKeys.detail(note.id), (read) => read && { ...read, ticket });
      if (!ticket) return;
      queryClient.setQueryData<InvoicePage>(invoiceKeys.list(ofTicket(ticket.id)), {
        data: [note],
        meta: { page: 1, per_page: 1, total: 1 },
      });
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: invoiceKeys.lists() });
    },
  });
}

export function useNoteOfTicket(ticketId: string | null) {
  const params = ofTicket(ticketId ?? "");
  return useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    select: ({ data }) => data.at(0) ?? null,
    enabled: ticketId !== null,
  });
}

export function useProducerDocument(producerId: string | null) {
  const canRead = useCan("partner:read");
  return useQuery({
    ...partnerQueryOptions(producerId ?? ""),
    select: ({ document }) => document,
    enabled: canRead && producerId !== null,
  });
}

export function useReceivedNotes(producerDocument: string | null, { enabled }: { enabled: boolean }) {
  return usePartnerFirst<Invoice>({
    queryKey: [...invoiceKeys.lists(), "received-of", producerDocument],
    hasPartner: producerDocument !== null,
    fetchPage: ({ ofPartner, page }, signal) =>
      fetchInvoices(
        {
          direction: "received",
          ...(ofPartner && producerDocument !== null ? { document: producerDocument } : {}),
          page,
          per_page: CHOICES_PER_PAGE,
        },
        signal,
      ),
    keep: (note, ofPartner) => canHaveTicket(note) && (ofPartner || note.issuer_document !== producerDocument),
    enabled,
  });
}

export function useChosenNote(noteId: string | null) {
  return useQuery({ ...invoiceQueryOptions(noteId ?? ""), enabled: noteId !== null, staleTime: 0 });
}
