import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";

export type RememberedKind = "id" | "option" | "date" | "month";

export type RememberedParams = Readonly<Record<string, RememberedKind>>;

export type RememberedValues = Readonly<Record<string, string>>;

export const PAGE_SIZE_PARAM = "por_pagina";

const HARVEST_PARAM = "safra";
const PAGE_SIZE: RememberedParams = { [PAGE_SIZE_PARAM]: "option" };
const PERIOD: RememberedParams = { periodo: "option", de: "date", ate: "date" };
const MONTHS: RememberedParams = { periodo: "option", mes_de: "month", mes_ate: "month" };

const TITLES: RememberedParams = {
  ...PERIOD,
  situacao: "option",
  parceiro: "id",
  categoria: "id",
  origem: "option",
  plantio: "id",
  maquina: "id",
  comprovante: "option",
  nota: "option",
  divergencia: "option",
  "nao-cobrado": "option",
};

const TRADE: RememberedParams = {
  ...PERIOD,
  produto: "id",
  safra: "id",
  situacao: "option",
  socio: "option",
};

export const REMEMBERED_SCREENS: Readonly<Record<string, RememberedParams>> = {
  "/auditoria/alteracoes": { ...PERIOD, quem: "id", assistente: "id", entidade: "option", acao: "option" },
  "/auditoria/requisicoes": { ...PERIOD, quem: "id", assistente: "id", metodo: "option", resultado: "option" },
  "/balanca/codigos/descontos": { balanca: "id", umidade: "option" },
  "/balanca/codigos/participantes": { vinculado: "option", papel: "option", balanca: "id", parceiro: "id" },
  "/balanca/codigos/produtos": { vinculado: "option", balanca: "id", produto: "id" },
  "/balanca/revisao": { mostrar: "option", balanca: "id" },
  "/balanca/tickets": {
    ...PERIOD,
    situacao: "option",
    sentido: "option",
    balanca: "id",
    origem: "option",
    produto: "id",
    parceiro: "id",
    papel: "option",
    avulsa: "option",
    corrigido: "option",
    negativo: "option",
    balanca_status: "option",
  },
  "/comercial/compras": { ...TRADE, produtor: "id" },
  "/comercial/compras/pedidos": { ...PERIOD, situacao: "option", produto: "id" },
  "/comercial/contratos": {
    situacao: "option",
    assinado: "option",
    tipo: "option",
    safra: "id",
    produto: "id",
    parceiro: "id",
    corretor: "id",
    pagamento: "option",
  },
  "/comercial/contratos-de-socios": {
    situacao: "option",
    socio: "id",
    comprador: "id",
    safra: "id",
    produto: "id",
  },
  "/comercial/contratos/servico": {
    situacao: "option",
    cliente: "id",
    safra: "id",
    produto: "id",
    assinado: "option",
  },
  "/comercial/lousa": { ...PERIOD, produto: "id" },
  "/comercial/retiradas": { ...TRADE, produtor: "id" },
  "/comercial/vendas/retiradas": { ...PERIOD, produto: "id", safra: "id", situacao: "option" },
  "/comercial/vendas": { ...TRADE, comprador: "id" },
  "/estoque/dividas-de-grao": { ...PERIOD, produto: "id", dono: "id", safra: "id", acao: "option" },
  "/estoque/movimentos": {
    ...PERIOD,
    tipo: "option",
    produto: "id",
    dono: "id",
    safra: "id",
    usada_na_safra: "id",
  },
  "/estoque/produtos": { categoria: "option", tipo: "option" },
  "/estoque/safras": { cultura: "option", vigente_em: "date" },
  "/estoque/saldos": {
    produto: "id",
    dono: "id",
    safra: "id",
    zerados: "option",
    negativo: "option",
    fechadas: "option",
    categoria: "option",
    tipo: "option",
  },
  "/financeiro/categorias": { tipo: "option" },
  "/financeiro/comissoes": { ...PERIOD, corretor: "id", situacao: "option" },
  "/financeiro/comissoes/devolucoes": { corretor: "id", situacao: "option" },
  "/financeiro/compras-de-insumos": {
    ...PERIOD,
    fornecedor: "id",
    produto: "id",
    situacao: "option",
    entrega: "option",
  },
  "/financeiro/contas-a-pagar": TITLES,
  "/financeiro/contas-a-receber": TITLES,
  "/financeiro/encontros-de-contas": {
    ...PERIOD,
    parceiro: "id",
    registrou: "id",
    lancou: "id",
    autor: "option",
    situacao: "option",
  },
  "/financeiro/fretes": { ...PERIOD, transportadora: "id", paga: "option" },
  "/financeiro/impostos-retidos": {
    ...PERIOD,
    por: "option",
    imposto: "id",
    produtor: "id",
    situacao: "option",
  },
  "/financeiro/impostos-retidos/impostos": { ativo: "option" },
  "/financeiro/lancamentos": { ...PERIOD, conta: "id", sentido: "option", categoria: "id", plantio: "id" },
  "/financeiro/pagamentos-a-funcionarios": {
    ...MONTHS,
    funcionario: "id",
    tipo: "option",
    situacao: "option",
    origem: "option",
  },
  "/financeiro/pagamentos-a-funcionarios/resumo": MONTHS,
  "/fiscal/notas": { ...PERIOD, sentido: "option", especie: "option", situacao: "option", operacao: "option" },
  "/fiscal/perfis/parceiros": { perfil: "id" },
  "/fiscal/produtos": { fiscal: "option" },
  "/fiscal/regras": { perfil: "id", destino: "option" },
  "/folha": { ...MONTHS, tipo: "option" },
  "/folha/configuracoes/rubricas": { natureza: "option", categoria: "option", situacao: "option" },
  "/folha/provisoes": { mostrar: "option" },
  "/formularios/emitidos": { ...PERIOD, modelo: "id" },
  "/formularios/modelos": { situacao: "option", tipo: "option" },
  "/funcionarios": { situacao: "option", tipo: "option" },
  "/lavoura/aplicacoes": {
    ...PERIOD,
    safra: "id",
    talhao: "id",
    propriedade: "id",
    produto: "id",
    situacao: "option",
  },
  "/lavoura/colheitas": { ...PERIOD, safra: "id", talhao: "id", propriedade: "id", destino: "id" },
  "/lavoura/comparacao": { safra: "id", unidade: "option" },
  "/lavoura/maquinas": { ...PAGE_SIZE, ativa: "option" },
  "/lavoura/talhoes": { propriedade: "id" },
  "/parceiros": { tipo: "option", incompletos: "option" },
  "/tarefas": {
    ...PERIOD,
    status: "option",
    situacao: "option",
    area: "id",
    setor: "id",
    responsavel: "id",
    pediu: "id",
    prioridade: "option",
  },
  "/tarefas/execucoes": { ...PERIOD, rotina: "id", situacao: "option", responsavel: "id" },
  "/tarefas/observacoes": {
    ...PERIOD,
    area: "id",
    setor: "id",
    situacao: "option",
    autor: "id",
    tipo: "option",
  },
  "/tarefas/rotinas": { area: "id", setor: "id", responsavel: "id" },
};

const NEUTRAL_PARAMS: ReadonlySet<string> = new Set(["aba", "publicado"]);

const ONE_RECORD_PARAMS: Readonly<Record<string, string>> = {
  origem: "origem_id",
  entidade: "registro",
  operacao: "operacao_id",
};

const NEEDS: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  "/balanca/tickets": { papel: "parceiro" },
};

const ID_WORDS: ReadonlySet<string> = new Set([ALL_HARVESTS_PARAM, "sem", "sem-safra", "companhia", "ex"]);

const PERMISSION_OF: Readonly<Record<string, string>> = {
  balanca: "scale:read",
  categoria: "category:read",
  cliente: "partner:read",
  comprador: "partner:read",
  conta: "account:read",
  corretor: "partner:read",
  destino: "partner:read",
  dono: "partner:read",
  fornecedor: "partner:read",
  funcionario: "partner:read",
  imposto: "withholding_tax:read",
  maquina: "field:read",
  parceiro: "partner:read",
  perfil: "tax_profile:read",
  plantio: "field:read",
  produto: "product:read",
  produtor: "partner:read",
  propriedade: "field:read",
  safra: "harvest:read",
  socio: "partner:read",
  talhao: "field:read",
  transportadora: "partner:read",
  usada_na_safra: "harvest:read",
};

const RECORD_ID = /[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

const PATTERNS: Readonly<Record<RememberedKind, RegExp>> = {
  id: new RegExp(`^(?:[a-z]{1,20}[.:])?${RECORD_ID.source}`, "i"),
  option: /^[\w-]{1,40}$/,
  date: /^\d{4}-\d{2}-\d{2}$/,
  month: /^\d{4}-\d{2}$/,
};

export function rememberedParamsOf(pathname: string): RememberedParams | null {
  if (!Object.hasOwn(REMEMBERED_SCREENS, pathname)) return null;
  return { ...REMEMBERED_SCREENS[pathname], ...PAGE_SIZE };
}

function isStorable(kind: RememberedKind, value: string): boolean {
  return PATTERNS[kind].test(value) || (kind === "id" && ID_WORDS.has(value));
}

export function cleanValues(params: RememberedParams, values: unknown): RememberedValues {
  if (typeof values !== "object" || values === null) return {};
  return Object.fromEntries(
    Object.entries(values).filter(
      (entry): entry is [string, string] =>
        typeof entry[1] === "string" && Object.hasOwn(params, entry[0]) && isStorable(params[entry[0]], entry[1]),
    ),
  );
}

export function rememberedValuesIn(params: RememberedParams, search: URLSearchParams): RememberedValues {
  const values = Object.fromEntries(
    Object.keys(params)
      .filter((name) => !(Object.hasOwn(ONE_RECORD_PARAMS, name) && search.has(ONE_RECORD_PARAMS[name])))
      .map((name) => [name, search.get(name)]),
  );
  return cleanValues(params, values);
}

export function carriesChoices(search: URLSearchParams): boolean {
  return [...search.keys()].some((name) => !NEUTRAL_PARAMS.has(name));
}

export function dependentsOf(screen: string, names: readonly string[]): string[] {
  const needs = Object.hasOwn(NEEDS, screen) ? NEEDS[screen] : {};
  return Object.keys(needs).filter((name) => names.includes(needs[name]));
}

export function permittedValues(
  screen: string,
  params: RememberedParams,
  values: RememberedValues,
  can: (permission: string) => boolean,
): RememberedValues {
  const refused = Object.keys(values).filter(
    (name) => params[name] === "id" && Object.hasOwn(PERMISSION_OF, name) && !can(PERMISSION_OF[name]),
  );
  const dropped = [...refused, ...dependentsOf(screen, refused)];
  return Object.fromEntries(Object.entries(values).filter(([name]) => !dropped.includes(name)));
}

export function hasFilters(values: RememberedValues): boolean {
  return Object.keys(values).some((name) => name !== PAGE_SIZE_PARAM);
}

export function pageSizeOnly(values: RememberedValues): RememberedValues {
  return Object.fromEntries(Object.entries(values).filter(([name]) => name === PAGE_SIZE_PARAM));
}

export function withoutAllHarvests(values: RememberedValues): RememberedValues {
  return Object.fromEntries(
    Object.entries(values).filter(([name, value]) => name !== HARVEST_PARAM || value !== ALL_HARVESTS_PARAM),
  );
}

export function recordIdOf(value: string): string | null {
  return RECORD_ID.exec(value)?.[0] ?? null;
}
