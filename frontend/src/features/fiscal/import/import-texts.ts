export const IMPORT_TEXTS = {
  title: "Importar notas",
  description:
    "Envie os XML, os PDF (DANFE) ou um .zip. Você confere tudo antes de importar. A importação guarda só a nota: nada muda no estoque, nos contratos ou nas contas.",
  nothingChanges: "Nada muda no estoque, nos contratos ou nas contas.",
  openBatches: "Lotes em aberto",
  limits: "XML até 1 MB · PDF até 5 MB · .zip até 50 MB · até 100 arquivos",
  dropHere: "Solte os arquivos aqui",
  dropOver: "Solte para enviar",
  dropMore: "Solte mais arquivos aqui ou",
  choose: "Escolher arquivos",
  folders: "Pastas não são enviadas. Abra a pasta e escolha os arquivos, ou envie um .zip.",
  tableCaption: "Arquivos do lote",
  waitReading: "Aguarde o fim da leitura para importar.",
  nothingReady: "Nenhuma nota pronta para importar.",
  waitQueue: "Aguarde o fim do envio.",
  notFoundTitle: "Lote não encontrado",
  notFoundText: "Este lote não existe, é de outra pessoa ou já foi apagado.",
  discardedAlert: "Este lote foi descartado. Nada foi importado.",
  inProgress: "A importação deste lote já está em andamento.",
  changed: "O lote mudou desde a última leitura. Confira as linhas e importe de novo.",
  unknownResult: "Não sabemos se a importação terminou.",
  zipSlow: "O .zip está demorando mais que o normal.",
  assistantBatch:
    "Lote criado pelo assistente. Os arquivos não passam pela conversa. Importe aqui ou volte à conversa e peça para importar.",
  assistantChoices: "As escolhas marcadas aqui valem só se você importar por esta página.",
  ownLimitHelp: "Abra ou descarte um dos lotes em aberto.",
  companyLimitHelp: "Os lotes abertos por outras pessoas expiram em até 24 horas. Tente de novo mais tarde.",
  pdfNotAttached: "Este PDF não foi adicionado: o XML dele não foi importado, ou a nota já tem um PDF.",
  pdfFieldsMissing: "Este PDF não foi importado porque faltaram os dados.",
  restoredLine: "Se tinha uma compra de grão que ainda vale, ou uma compra de insumos registrada a partir dela, voltou ligada a essa compra. Outro vínculo não volta.",
  restoreHelp:
    "A nota volta para a lista com os arquivos que tinha. Se tinha uma compra de grão que ainda vale, ou uma compra de insumos registrada a partir dela, volta ligada a essa compra. Outro vínculo não volta.",
  upgradeHelp: "Os dados passam a vir do XML e não mudam mais. O arquivo antigo fica guardado.",
  signatureHelp: "Só importe se você conhece quem enviou o arquivo.",
  restoreLabel: "Restaurar a nota removida",
  upgradeLabel: "Usar este XML na nota",
  keepSignatureLabel: 'Manter esta nota marcada como "Assinatura não verificada"',
} as const;

export function discardBatchText(count: number): string {
  return count === 1
    ? "O arquivo enviado é apagado e nada é importado."
    : `Os ${count} arquivos enviados são apagados e nada é importado.`;
}

export function removeFileText(kind: "zip-one" | "zip-many" | "zip-expanding" | "pdf-data", count: number): string {
  switch (kind) {
    case "zip-one":
      return "O arquivo que veio dele também sai.";
    case "zip-many":
      return `Os ${count} arquivos que vieram dele também saem.`;
    case "zip-expanding":
      return "Nada dele será importado.";
    case "pdf-data":
      return "Os dados digitados neste PDF também saem.";
  }
}

export function importButtonLabel(count: number): string {
  return count === 1 ? "Importar 1 nota" : `Importar ${count} notas`;
}
