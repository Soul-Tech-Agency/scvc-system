const STRONG = [/\bAGPL/i, /(^|[^A-Z])GPL/i, /\bSSPL/i];
const WEAK = [/\bLGPL/i, /\bMPL/i];
const NO_EXPRESSION = /^$|see license in/i;
const UNKNOWN = /unknown|unlicensed/i;
const DEPRECATED = new Map([
  ["LGPL-2.1", "LGPL-2.1-ONLY"],
  ["LGPL-2.1+", "LGPL-2.1-OR-LATER"],
  ["LGPL-3.0", "LGPL-3.0-ONLY"],
  ["LGPL-3.0+", "LGPL-3.0-OR-LATER"],
]);
const RANK = { permissive: 0, weak: 1, denied: 2, strong: 3 };
const EXCEPTIONS = new Set(
  [
    "LLVM-exception",
    "Classpath-exception-2.0",
    "GCC-exception-2.0",
    "GCC-exception-3.1",
    "Autoconf-exception-2.0",
    "Autoconf-exception-3.0",
    "Bison-exception-2.2",
    "Font-exception-2.0",
    "Linux-syscall-note",
    "OpenJDK-assembly-exception-1.0",
    "Qt-LGPL-exception-1.1",
    "Swift-exception",
    "Universal-FOSS-exception-1.0",
    "WxWindows-exception-3.1",
  ].map((id) => id.toUpperCase()),
);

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
      const exception = tokens[i++];
      if (exception === undefined || !EXCEPTIONS.has(exception.toUpperCase())) fail();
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

export const classifyAllowed = (expression, allowed) => {
  const ids = new Set(allowed.map((id) => id.toUpperCase()));
  const leaf = (id) => {
    const kind = classifyId(id);
    if (kind === "strong") return "strong";
    if (UNKNOWN.test(id)) return "denied";
    const upper = id.toUpperCase();
    const named = ids.has(DEPRECATED.get(upper) ?? upper) || (upper.endsWith("+") && ids.has(upper.slice(0, -1)));
    return named ? kind : "denied";
  };
  if (NO_EXPRESSION.test(expression.trim())) return "denied";
  try {
    return parse(expression, leaf);
  } catch {
    return hasStrong(expression) ? "strong" : "denied";
  }
};

const tomlTokens = (text) => {
  const tokens = [];
  let i = 0;
  const fail = (why) => {
    throw new Error(`deny.toml: ${why}`);
  };
  const until = (close, escapes) => {
    let value = "";
    while (i < text.length) {
      if (escapes && text[i] === "\\") {
        value += text[i + 1] ?? "";
        i += 2;
        continue;
      }
      if (text.startsWith(close, i)) {
        i += close.length;
        return value;
      }
      if (close.length === 1 && text[i] === "\n") fail("unterminated string");
      value += text[i++];
    }
    return fail("unterminated string");
  };
  while (i < text.length) {
    const c = text[i];
    if (c === "#") {
      while (i < text.length && text[i] !== "\n") i += 1;
    } else if (c === "\n") {
      tokens.push({ type: "newline" });
      i += 1;
    } else if (/\s/.test(c)) {
      i += 1;
    } else if (text.startsWith('"""', i)) {
      i += 3;
      tokens.push({ type: "string", value: until('"""', true) });
    } else if (text.startsWith("'''", i)) {
      i += 3;
      tokens.push({ type: "string", value: until("'''", false) });
    } else if (c === '"' || c === "'") {
      i += 1;
      tokens.push({ type: "string", value: until(c, c === '"') });
    } else if ("[]=,{}".includes(c)) {
      tokens.push({ type: "punct", value: c });
      i += 1;
    } else {
      const start = i;
      while (i < text.length && !/[\s#"'[\]=,{}]/.test(text[i])) i += 1;
      tokens.push({ type: "bare", value: text.slice(start, i) });
    }
  }
  return tokens;
};

export const denyAllowList = (toml) => {
  const tokens = tomlTokens(toml);
  const fail = (why) => {
    throw new Error(`deny.toml: ${why}`);
  };
  const isPunct = (t, v) => t?.type === "punct" && t.value === v;
  const headers = [];
  tokens.forEach((t, i) => {
    const lineStart = i === 0 || tokens[i - 1].type === "newline";
    if (lineStart && isPunct(t, "[")) {
      const name = isPunct(tokens[i + 1], "[") ? null : tokens[i + 1];
      headers.push({ at: i, name: name?.type === "bare" && isPunct(tokens[i + 2], "]") ? name.value : null });
    }
  });
  const licenses = headers.filter((h) => h.name === "licenses");
  if (licenses.length !== 1) fail(`expected one [licenses] table, found ${licenses.length}`);
  const start = licenses[0].at + 3;
  const end = headers.find((h) => h.at > licenses[0].at)?.at ?? tokens.length;
  let ids = null;
  for (let i = start; i < end; i += 1) {
    const lineStart = tokens[i - 1].type === "newline";
    if (!(lineStart && tokens[i].type === "bare" && tokens[i].value === "allow")) continue;
    if (ids) fail("duplicate licenses.allow");
    if (!isPunct(tokens[i + 1], "=") || !isPunct(tokens[i + 2], "[")) fail("licenses.allow is not an array");
    ids = [];
    let j = i + 3;
    for (; j < end && !isPunct(tokens[j], "]"); j += 1) {
      const t = tokens[j];
      if (t.type === "string") ids.push(t.value);
      else if (!(t.type === "newline" || isPunct(t, ","))) fail("licenses.allow holds something other than strings");
    }
    if (j >= end) fail("licenses.allow is not closed");
    i = j;
  }
  if (!ids?.length) fail("no licenses.allow list");
  return ids;
};

export const cargoLicense = (license) => String(license ?? "").replace(/\s*\/\s*/g, " OR ");

const licenseText = (value) => (typeof value === "string" ? value : typeof value?.type === "string" ? value.type : "");

export const packageLicense = (pkg) => {
  const single = licenseText(pkg?.license).trim();
  if (single) return single;
  const list = Array.isArray(pkg?.licenses) ? pkg.licenses.map(licenseText).map((id) => id.trim()) : [];
  if (list.length && list.every(Boolean)) return list.length === 1 ? list[0] : list.map((id) => `(${id})`).join(" OR ");
  return "";
};

export const sanitize = (value) => String(value ?? "").replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]+/g, " ").trim();
