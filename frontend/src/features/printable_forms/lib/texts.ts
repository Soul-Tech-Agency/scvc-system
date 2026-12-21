export const TEXTS = {
  areaGroup: "Fichas e formulários",
  templates: "Modelos",
  issuedTitle: "Formulários emitidos",
  documentBadge: "Documento",
  formBadge: "Ficha",
  freeFieldsGroup: "Campos livres",
  removedChip: "(removido)",
  variableNotOffered: "Esta variável não existe para os dados escolhidos.",
  freeFieldRemoved: "Este campo livre foi removido.",
  backToTemplates: "Voltar para Modelos",
  templateGone: "Este modelo não existe mais.",
  documentGone: "Este documento não existe mais.",
  archivedForIssue: "Este modelo está arquivado. Reative-o para emitir.",
  retry: "Tentar de novo",
  refreshPreview: "Atualizar a prévia",
  notice: {
    invalid: "Corrija os campos marcados para atualizar a prévia.",
    tooMany: "Muitas tentativas. Tente novamente mais tarde.",
    busy: "O sistema está ocupado. Tente de novo em instantes.",
    network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
    tooLarge: "O pedido é grande demais.",
  },
  preview: {
    title: "Prévia",
    loading: "Montando a prévia…",
    updating: "Atualizando a prévia…",
    zoomGroup: "Zoom da página",
    zoomFit: "Ajustar",
    zoomFitName: "Zoom da página: ajustar à largura",
    zoom100Name: "Zoom da página: 100%",
    zoom150Name: "Zoom da página: 150%",
    enlarge: "Ampliar",
    enlargeName: "Ampliar a página",
    tooLongShort: "O documento passa de 10 páginas.",
    close: "Fechar",
  },
};

export function pagesText(count: number): string {
  return count === 1 ? "1 página" : `${count} páginas`;
}

export function pageCountStatus(count: number): string {
  return count === 1 ? "O documento tem 1 página." : `O documento tem ${count} páginas.`;
}

export function pageCaption(page: number, total: number): string {
  return `Página ${page} de ${total}`;
}

export function thousands(value: number): string {
  return new Intl.NumberFormat("pt-BR").format(value);
}
