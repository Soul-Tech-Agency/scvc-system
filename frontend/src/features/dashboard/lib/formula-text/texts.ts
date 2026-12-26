export const FORMULA_ERRORS = {
  missingAfter: (symbol: string) => `Falta um número depois de ${symbol}.`,
  missingOperation: "Falta uma operação entre os dois números.",
  unclosed: "Falta fechar um parêntese.",
  unopened: "Há um parêntese fechado a mais.",
  unknown: (name: string) => `Não conheço “${name}”. Escolha um nome da lista.`,
  repeatedCard: "Há mais de um card com este título. Escolha o card na lista.",
  circle: (title: string) => `Este card já usa ${title}. Um não pode depender do outro.`,
  several: (title: string) => `${title} mostra mais de um valor. Escolha um card com um valor só.`,
  severalHere: (title: string) => `O card ${title} usa este card, que precisa ter um valor só. Escolha o tipo de safra.`,
  tooManyThere: (title: string) =>
    `Com esta mudança, a fórmula do card ${title} passa de 12 números. Use menos números neste card ou no card ${title}.`,
  noFunction: (name: string, list: string) => `A função ${name} não existe aqui. Funções que você pode usar: ${list}.`,
  missingOpen: (name: string) => `Falta abrir um parêntese depois de ${name}.`,
  twoNumbers: (name: string) => `${name} precisa de pelo menos dois números, separados por ponto e vírgula.`,
  writeLike: (name: string, signature: string) => `Escreva ${name} assim: ${signature}.`,
  condition: "SE começa com uma comparação entre dois números, como 5>3.",
  comparisonOutside: "Uma comparação só pode ser a primeira parte de SE, como em SE(5>3;1;0).",
  places: "ARRED precisa de um número fixo de 0 a 6 para as casas decimais.",
  commaBetween: "Dentro de uma função, separe os números com ponto e vírgula, como em SOMA(1;2).",
  separatorOutside: "Use “;” só entre as partes de uma função, como em SOMA(1;2).",
  dot: "Use vírgula para as casas decimais e não use ponto.",
  percent: (typed: string, decimal: string) => `Escreva ${decimal} no lugar de ${typed}%.`,
  tooDeep:
    "A fórmula tem parênteses ou funções demais, uns dentro dos outros. Simplifique a fórmula para salvar.",
};

export const FIGURE_WORDS = {
  untyped: "sem tipo de safra",
  due: (date: string) => `até ${date}`,
  card: (title: string) => `Card: ${title}`,
  gone: "não encontrado",
  locked: "sem permissão",
  hidden: "nome oculto",
  hiddenHelp: "Você não tem permissão para ver este nome. Peça a um dono da companhia para liberar o acesso.",
};

export const FORMULA_BAR = {
  label: "Fórmula",
  choose: "Escolha o número, a função ou o card",
  goToError: "Ir para o erro",
  filters: "Detalhes do número",
  optionCount: (count: number) => (count === 1 ? "1 opção" : `${count} opções`),
};
