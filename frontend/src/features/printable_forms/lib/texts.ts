export { pageCaption, pageCountStatus, pagesText } from "@/components/shared/pages-preview";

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
  archivedForEdit: "Este modelo está arquivado. Reative-o para editar.",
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
};

export function thousands(value: number): string {
  return new Intl.NumberFormat("pt-BR").format(value);
}
