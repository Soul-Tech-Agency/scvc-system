import type { DocumentType } from "../api/types";

export const TITLE_DOCUMENT_TYPES = ["nota_fiscal", "boleto", "cupom", "contrato", "pedido", "outro"] as const;
export const SETTLEMENT_DOCUMENT_TYPES = ["comprovante", "recibo", "outro"] as const;

export const TYPE_LABELS: Readonly<Record<DocumentType, string>> = {
  nota_fiscal: "Nota fiscal",
  boleto: "Boleto",
  cupom: "Notinha/cupom",
  contrato: "Contrato",
  pedido: "Pedido",
  comprovante: "Comprovante de pagamento",
  recibo: "Recibo",
  outro: "Outro",
};

export const ACCOUNT_GROUP_ORDER: readonly DocumentType[] = ["nota_fiscal", "boleto", "cupom", "contrato", "pedido", "outro"];
export const SETTLEMENT_GROUP_ORDER: readonly DocumentType[] = ["comprovante", "recibo", "outro"];
export const OTHER_OF_SETTLEMENT_LABEL = "Outro (da baixa)";

export const MAX_DOCUMENTS = 10;
export const MAX_BYTES = 20 * 1024 * 1024;
export const ACCEPT_ALL = ".pdf,.jpg,.jpeg,.png,.heic,.heif,.xml";
export const ACCEPT_NO_XML = ".pdf,.jpg,.jpeg,.png,.heic,.heif";

export const FILE_MESSAGES = {
  type: "Use um arquivo PDF, JPG, PNG, HEIC ou XML.",
  tooLarge: "O arquivo passa de 20 MB. Escolha um menor.",
  empty: "O arquivo está vazio.",
} as const;

export const FILE_MESSAGES_NO_XML = {
  ...FILE_MESSAGES,
  type: "Use um arquivo PDF, JPG, PNG ou HEIC.",
} as const;

export const DOCUMENT_TEXTS = {
  heading: "Documentos",
  attach: "Anexar documento",
  attachReceipt: "Anexar comprovante",
  none: "Nenhum documento nesta conta.",
  limit: "Esta conta já tem 10 documentos.",
  receiptLimit: "Esta baixa já tem 10 documentos.",
  loadError: "Não foi possível carregar os documentos.",
  retry: "Tentar de novo",
  restricted: "—",
  noInvoice: "Sem nota fiscal",
  invoiceIssued: "Nota fiscal: emitida pelo sistema",
  invoiceImported: "Nota fiscal: importada",
  mismatchLine: "Divergência de valor nos comprovantes",
  search: "Buscar por nome ou descrição",
  view: "Ver",
  download: "Baixar",
  originalName: "Nome do arquivo",
  downloadName: "Nome ao baixar",
  linksTitle: "Ver vínculos",
  versions: "Versões anteriores",
  versionsLoading: "Carregando as versões…",
  versionsError: "Não foi possível carregar as versões.",
  unverified: "Assinatura não verificada",
  verified: "Assinatura verificada",
  refund: "Comprovante da devolução",
  reversed: "Baixa estornada",
  reversedExplained: "A baixa foi estornada. O comprovante continua guardado.",
  reversedPayment: "Pagamento estornado",
  reversedPaymentExplained: "O pagamento foi estornado. O comprovante continua guardado.",
  noneInPayment: "Nenhum documento neste pagamento.",
  paymentRestricted: "Os comprovantes deste pagamento não podem ser mostrados aqui.",
  paymentLimit: "Este pagamento já tem 10 documentos.",
  duplicate: "Possível duplicidade",
  divergence: "Divergência de valor",
  offset: "Compensado na troca",
  capturedAt: "Foto tirada em",
  noReceipt: "Sem comprovante",
  withReceipt: "Com comprovante",
} as const;

export function missingReceiptLine(count: number | null): string {
  if (count === null || count === 0) return "Sem comprovante em alguma baixa";
  return count === 1 ? "Sem comprovante em 1 baixa" : `Sem comprovante em ${count} baixas`;
}

export function documentCountLabel(count: number): string {
  return count === 1 ? "1 documento" : `${count} documentos`;
}

export function linkedToLine(accounts: number, settlements: number): string | null {
  const parts: string[] = [];
  if (accounts > 0) parts.push(accounts === 1 ? "1 conta" : `${accounts} contas`);
  if (settlements > 0) parts.push(settlements === 1 ? "1 baixa" : `${settlements} baixas`);
  if (parts.length === 0) return null;
  return `Vinculado a ${parts.join(" e ")}`;
}

export function kindLabelOf(file: Pick<File, "name">): string {
  const name = file.name.toLowerCase();
  if (name.endsWith(".xml")) return "XML da nota";
  if (name.endsWith(".pdf")) return "PDF";
  if (name.endsWith(".png")) return "PNG";
  if (name.endsWith(".heic") || name.endsWith(".heif")) return "HEIC";
  return "JPG";
}
