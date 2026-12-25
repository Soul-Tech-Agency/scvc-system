export const FORMULA_ERRORS = {
  missingAfter: (symbol: string) => `Falta um número depois de ${symbol}.`,
  missingOperation: "Falta uma operação entre os dois números.",
  unclosed: "Falta fechar um parêntese.",
  unopened: "Há um parêntese fechado a mais.",
  unknown: (name: string) => `Não conheço "${name}". Escolha um nome da lista.`,
  notYet: "Ainda não dá para usar funções. Faça a conta com + - * / e parênteses.",
  dot: "Use vírgula para as casas decimais e não use ponto.",
  percent: (typed: string, decimal: string) => `Escreva ${decimal} no lugar de ${typed}%.`,
  tooDeep:
    "A conta tem parênteses ou funções demais, uns dentro dos outros. Simplifique a conta para salvar.",
};
