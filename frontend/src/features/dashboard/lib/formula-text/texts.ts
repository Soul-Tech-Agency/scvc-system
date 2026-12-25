export const FORMULA_ERRORS = {
  missingAfter: (symbol: string) => `Falta um número depois de ${symbol}.`,
  missingOperation: "Falta uma operação entre os dois números.",
  unclosed: "Falta fechar um parêntese.",
  unopened: "Há um parêntese fechado a mais.",
  unknown: (name: string) => `Não conheço "${name}". Escolha um nome da lista.`,
  noCards: "Ainda não dá para usar outro card na conta.",
  noFunction: (name: string, list: string) => `A função ${name} não existe aqui. Funções que você pode usar: ${list}.`,
  missingOpen: (name: string) => `Falta abrir um parêntese depois de ${name}.`,
  twoNumbers: (name: string) => `${name} precisa de pelo menos dois números, separados por ponto e vírgula.`,
  writeLike: (name: string, signature: string) => `Escreva ${name} assim: ${signature}.`,
  condition: "SE começa com uma comparação entre dois números, como 5>3.",
  comparisonOutside: "Uma comparação só pode ser a primeira parte de SE, como em SE(5>3;1;0).",
  places: "ARRED precisa de um número fixo de 0 a 6 para as casas decimais.",
  commaBetween: "Dentro de uma função, separe os números com ponto e vírgula, como em SOMA(1;2).",
  separatorOutside: 'Use ";" só entre as partes de uma função, como em SOMA(1;2).',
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
  choose: "Escolha o número ou a função",
  goToError: "Ir para o erro",
  filters: "Filtros",
  optionCount: (count: number) => (count === 1 ? "1 opção" : `${count} opções`),
};
