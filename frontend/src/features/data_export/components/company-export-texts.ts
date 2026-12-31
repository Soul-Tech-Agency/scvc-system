import { APP_NAME } from "@/lib/brand";

export const COMPANY_EXPORTS_TEXTS = {
  title: "Dados exportados",
  crumb: "Companhias",
  description: `Depois que uma companhia é apagada, o ${APP_NAME} não guarda mais os dados dela. O arquivo .zip é a sua cópia: baixe e guarde.`,
  xmlNotice: "Guarde os XMLs das notas fiscais por 5 anos. É uma obrigação legal da empresa.",
  caption: "Arquivos de dados das companhias apagadas",
  company: "Companhia",
  situation: "Situação",
  size: "Tamanho",
  readyAt: "Pronto em",
  expiresAt: "Disponível até",
  actions: "Ações",
  building: "Montando o arquivo. Isso pode levar alguns minutos.",
  download: "Baixar .zip",
  stillBuilding:
    "Ainda estamos montando o arquivo. Avisamos por e-mail e WhatsApp quando estiver pronto.",
  emptyTitle: "Nenhum arquivo de dados",
  emptyText:
    "Quando uma companhia sua for apagada, o arquivo com os dados dela aparece aqui.",
  emptyAction: "Voltar às companhias",
} as const;

export const COMPANY_EXPORT_BADGE_LABELS = {
  building: "Preparando",
  ready: "Pronto",
  expired: "Expirado",
  refused: "Não montado",
} as const;

export function expiredText(date: string): string {
  return `O arquivo foi apagado em ${date}.`;
}

export function readyText(companyName: string): string {
  return `O arquivo de ${companyName} está pronto.`;
}

export function downloadName(companyName: string, size: string | null): string {
  const name = `Baixar .zip de ${companyName}`;
  return size ? `${name}, ${size}` : name;
}
