export const PAYROLL_PATH = "/folha";
export const PAYROLL_SETTINGS_PATH = "/folha/configuracoes";
export const PAYROLL_RUBRICS_PATH = "/folha/configuracoes/rubricas";
export const PAYROLL_SECTORS_PATH = "/folha/configuracoes/setores";
export const PAYROLL_SECTOR_COSTS_PATH = "/folha/relatorios/centros-de-custo";
export const PAYROLL_ALLOCATIONS_PATH = "/folha/rateio";
export const PAYROLL_NEW_RUN_PATH = "/folha/nova";
export const PAYROLL_IMPORT_PATH = "/folha/importar";

export function runPath(id: string): string {
  return `/folha/${id}`;
}

export function correctRunPath(id: string): string {
  return `${PAYROLL_NEW_RUN_PATH}?corrigir=${id}`;
}

export function newRunPath(competence: string): string {
  return `${PAYROLL_NEW_RUN_PATH}?competencia=${competence}`;
}

export function chargesPath(competence: string): string {
  return `/folha/encargos?competencia=${competence}`;
}

export function reconciliationPath(competence: string): string {
  return `/folha/conciliacao?competencia=${competence}`;
}

export function employeePaymentPath(paymentId: string): string {
  return `/financeiro/pagamentos-a-funcionarios/${paymentId}`;
}

export function payableTitlePath(titleId: string): string {
  return `/financeiro/contas-a-pagar/${titleId}`;
}
