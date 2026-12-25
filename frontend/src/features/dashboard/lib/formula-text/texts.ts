export const FORMULA_ERRORS = {
  missingAfter: (symbol: string) => `Falta um número depois de ${symbol}.`,
  missingOperation: "Falta uma operação entre os dois números.",
  unclosed: "Falta fechar um parêntese.",
  unopened: "Há um parêntese fechado a mais.",
  unknown: (name: string) => `Não conheço "${name}". Escolha um nome da lista.`,
  notYet: "Ainda não dá para usar funções. Faça a conta com + - * / e parênteses.",
  notHere: (symbol: string) => `Não dá para usar "${symbol}" aqui. Faça a conta com + - * / e parênteses.`,
  dot: "Use vírgula para as casas decimais e não use ponto.",
  percent: (typed: string, decimal: string) => `Escreva ${decimal} no lugar de ${typed}%.`,
  tooDeep:
    "A conta tem parênteses ou funções demais, uns dentro dos outros. Simplifique a conta para salvar.",
};

export const FIGURE_WORDS = {
  untyped: "sem tipo",
  due: (date: string) => `até ${date}`,
  gone: "não encontrado",
  locked: "sem permissão",
  hidden: "nome oculto",
  hiddenHelp: "Você não tem permissão para ver este nome. Peça a um dono da companhia para liberar o acesso.",
};

export const FORMULA_BAR = {
  label: "Conta",
  goToError: "Ir para o erro",
  filters: "Filtros",
  optionCount: (count: number) => (count === 1 ? "1 opção" : `${count} opções`),
};
