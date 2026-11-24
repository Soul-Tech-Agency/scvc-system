const STRONG = [/\bAGPL/i, /(^|[^A-Z])GPL/i, /\bSSPL/i];
const WEAK = [/\bLGPL/i, /\bMPL/i];
const UNKNOWN = /^$|unknown|unlicensed|see license in/i;
const RANK = { permissive: 0, weak: 1, strong: 2, denied: 3 };

const classifyId = (id) => {
  if (STRONG.some((p) => p.test(id.replace(/\bLGPL/gi, "")))) return "strong";
  if (WEAK.some((p) => p.test(id))) return "weak";
  return "permissive";
};

const tokenize = (expression) => expression.match(/\(|\)|[^\s()]+/g) ?? [];

const parse = (expression, leaf) => {
  const tokens = tokenize(expression);
  let i = 0;
  const peek = () => tokens[i]?.toUpperCase();
  const fail = () => {
    throw new Error(`Invalid license expression: ${expression}`);
  };
  const atom = () => {
    const token = tokens[i++];
    if (token === undefined || token === ")") fail();
    if (token === "(") {
      const kind = or();
      if (tokens[i++] !== ")") fail();
      return kind;
    }
    if (["AND", "OR", "WITH"].includes(token.toUpperCase())) fail();
    const kind = leaf(token);
    if (peek() === "WITH") {
      i += 1;
      if (tokens[i++] === undefined) fail();
    }
    return kind;
  };
  const and = () => {
    let kind = atom();
    while (peek() === "AND") {
      i += 1;
      const right = atom();
      if (RANK[right] > RANK[kind]) kind = right;
    }
    return kind;
  };
  const or = () => {
    let kind = and();
    while (peek() === "OR") {
      i += 1;
      const right = and();
      if (RANK[right] < RANK[kind]) kind = right;
    }
    return kind;
  };
  const kind = or();
  if (i !== tokens.length) fail();
  return kind;
};

const hasStrong = (expression) => tokenize(expression).some((token) => classifyId(token) === "strong");

export const classify = (expression) => {
  if (UNKNOWN.test(expression.trim())) return "unknown";
  try {
    return parse(expression, classifyId);
  } catch {
    return hasStrong(expression) ? "strong" : "unknown";
  }
};

export const classifyAllowed = (expression, allowed) => {
  const ids = new Set(allowed.map((id) => id.toUpperCase()));
  const leaf = (id) => {
    const kind = classifyId(id);
    if (ids.has(id.toUpperCase())) return kind;
    return kind === "strong" ? "strong" : "denied";
  };
  if (UNKNOWN.test(expression.trim())) return "denied";
  try {
    return parse(expression, leaf);
  } catch {
    return hasStrong(expression) ? "strong" : "denied";
  }
};

export const denyAllowList = (toml) => {
  const section = toml.match(/^\[licenses\][^\n]*\n([\s\S]*?)(?=^\[|(?![\s\S]))/m)?.[1] ?? "";
  const list = section.match(/^allow\s*=\s*\[([\s\S]*?)\]/m)?.[1] ?? "";
  const ids = [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  if (!ids.length) throw new Error("No [licenses] allow list found in deny.toml");
  return ids;
};

export const sanitize = (value) => String(value ?? "").replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]+/g, " ").trim();
