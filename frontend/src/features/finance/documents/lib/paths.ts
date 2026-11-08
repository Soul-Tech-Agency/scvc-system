export const INVOICES_PATH = "/fiscal/notas";

export function invoicePath(id: string): string {
  return `${INVOICES_PATH}/${id}`;
}
