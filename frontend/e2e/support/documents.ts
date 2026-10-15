function checkDigit(digits: string, length: number): number {
  let sum = 0;
  for (let index = 0; index < length; index += 1) {
    sum += Number(digits[index]) * (length + 1 - index);
  }
  const remainder = sum % 11;
  return remainder < 2 ? 0 : 11 - remainder;
}

export function randomCpf(): string {
  let base = "";
  while (base.length < 9) base += String(Math.floor(Math.random() * 10));
  if (/^(\d)\1*$/.test(base)) return randomCpf();
  const first = checkDigit(base, 9);
  const second = checkDigit(`${base}${first}`, 10);
  return `${base}${first}${second}`;
}

export function randomMobile(): string {
  let rest = "";
  while (rest.length < 8) rest += String(Math.floor(Math.random() * 10));
  return `149${rest}`;
}

const CNPJ_ALPHABET = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const FIRST_CNPJ_WEIGHTS = [5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
const SECOND_CNPJ_WEIGHTS = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];

function cnpjDigit(characters: string, weights: number[]): number {
  let sum = 0;
  for (let index = 0; index < weights.length; index += 1) {
    sum += (characters.charCodeAt(index) - 48) * weights[index];
  }
  const remainder = sum % 11;
  return remainder < 2 ? 0 : 11 - remainder;
}

export function randomAlphanumericCnpj(): string {
  let base = "";
  while (base.length < 12) {
    base += CNPJ_ALPHABET[Math.floor(Math.random() * CNPJ_ALPHABET.length)];
  }
  if (!/[A-Z]/.test(base)) return randomAlphanumericCnpj();
  const first = cnpjDigit(base, FIRST_CNPJ_WEIGHTS);
  const second = cnpjDigit(`${base}${first}`, SECOND_CNPJ_WEIGHTS);
  return `${base}${first}${second}`;
}
