export const REQUESTS_PATH = "/comercial/compras/pedidos";
export const NEW_REQUEST_PATH = `${REQUESTS_PATH}/novo`;
export const SETTINGS_PATH = `${REQUESTS_PATH}/configuracoes`;
export const MEMBERS_PATH = "/membros";

export function requestHref(id: string): string {
  return `${REQUESTS_PATH}/${id}`;
}

export function editRequestHref(id: string): string {
  return `${REQUESTS_PATH}/${id}/editar`;
}

export function historyHref(id: string): string {
  return `/auditoria/alteracoes?entidade=purchase_request&registro=${id}`;
}

export function productHref(id: string): string {
  return `/estoque/produtos/${id}`;
}

export function taskHref(id: string): string {
  return `/tarefas/${id}`;
}

export function taskText(task: { number: number }): string {
  return `Da tarefa nº ${task.number}`;
}
