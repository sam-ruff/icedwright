// A reader for the block-style YAML subset GitHub workflows here use: mappings, sequences,
// plain and quoted scalars, single-line flow sequences and literal or folded block scalars.
// Anything outside that subset (anchors, aliases, tags, flow mappings, multi-line plain
// scalars) throws, so a workflow can never be misread into passing. Scalars stay strings.

export function parseYaml(text, file = "<yaml>") {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const state = { lines, index: 0, file };
  skipBlank(state);
  if (state.index < lines.length && lines[state.index].trim() === "---") {
    state.index += 1;
  }
  skipBlank(state);
  if (state.index >= lines.length) return null;
  const value = parseBlock(state, indentOf(lines[state.index]));
  skipBlank(state);
  if (state.index < lines.length) fail(state, "unexpected content");
  return value;
}

function fail(state, message) {
  throw new Error(`${state.file}:${state.index + 1}: ${message}`);
}

function indentOf(line) {
  return line.length - line.trimStart().length;
}

function isBlank(line) {
  const trimmed = line.trim();
  return trimmed === "" || trimmed.startsWith("#");
}

function skipBlank(state) {
  while (state.index < state.lines.length && isBlank(state.lines[state.index])) state.index += 1;
}

function peek(state) {
  skipBlank(state);
  if (state.index >= state.lines.length) return null;
  const line = state.lines[state.index];
  if (line.includes("\t") && /^\s*\t/.test(line)) fail(state, "tabs are not allowed for indentation");
  return { indent: indentOf(line), content: stripComment(line.trim()) };
}

function isSequenceItem(content) {
  return content === "-" || content.startsWith("- ");
}

function parseBlock(state, indent) {
  const next = peek(state);
  if (next === null) return null;
  return isSequenceItem(next.content) ? parseSequence(state, next.indent) : parseMapping(state, next.indent);
}

// Strips a trailing comment: a `#` outside quotes that starts the text or follows whitespace.
export function stripComment(text) {
  let quote = null;
  for (let i = 0; i < text.length; i += 1) {
    const c = text[i];
    if (quote) {
      if (c === quote) {
        if (quote === "'" && text[i + 1] === "'") i += 1;
        else quote = null;
      } else if (c === "\\" && quote === '"') i += 1;
    } else if (c === "'" || c === '"') {
      if (i === 0 || /[\s:[,]/.test(text[i - 1])) quote = c;
    } else if (c === "#" && (i === 0 || /\s/.test(text[i - 1]))) {
      return text.slice(0, i).trimEnd();
    }
  }
  return text;
}

function splitKey(state, content) {
  let key;
  let rest;
  if (content.startsWith('"') || content.startsWith("'")) {
    const end = content.indexOf(content[0], 1);
    if (end < 0 || content[end + 1] !== ":") fail(state, "bad quoted key");
    key = content.slice(1, end);
    rest = content.slice(end + 2);
  } else {
    const match = /^([^:]+?):(\s|$)/.exec(content);
    if (!match) fail(state, `expected "key: value", found ${JSON.stringify(content)}`);
    key = match[1].trim();
    rest = content.slice(match[0].length);
  }
  return [key, rest.trim()];
}

function parseMapping(state, indent) {
  const map = {};
  for (;;) {
    const next = peek(state);
    if (next === null || next.indent < indent) break;
    if (next.indent > indent) fail(state, "unexpected indentation");
    if (isSequenceItem(next.content)) break;
    const [key, rest] = splitKey(state, next.content);
    if (Object.hasOwn(map, key)) fail(state, `duplicate key ${key}`);
    state.index += 1;
    map[key] = parseValue(state, indent, rest, true);
  }
  return map;
}

function parseSequence(state, indent) {
  const list = [];
  for (;;) {
    const next = peek(state);
    if (next === null || next.indent < indent) break;
    if (next.indent > indent) fail(state, "unexpected indentation");
    if (!isSequenceItem(next.content)) break;
    const raw = state.lines[state.index];
    const afterDash = raw.slice(indentOf(raw) + 1);
    const rest = stripComment(afterDash.trim());
    if (rest === "") {
      state.index += 1;
      list.push(parseBlock(state, indent + 1));
      continue;
    }
    const itemIndent = indent + 1 + (afterDash.length - afterDash.trimStart().length);
    if (/^([^'"[{][^:]*?|"[^"]*"|'[^']*'):(\s|$)/.test(rest)) {
      // A mapping that starts on the dash line: re-read the line as if the dash were a space.
      state.lines[state.index] = " ".repeat(itemIndent) + afterDash.trimStart();
      list.push(parseMapping(state, itemIndent));
      continue;
    }
    state.index += 1;
    list.push(parseValue(state, indent, rest, false));
  }
  return list;
}

function parseValue(state, indent, rest, inMapping) {
  if (rest === "") {
    const next = peek(state);
    if (next === null) return null;
    if (next.indent > indent) return parseBlock(state, next.indent);
    if (inMapping && next.indent === indent && isSequenceItem(next.content)) return parseSequence(state, indent);
    return null;
  }
  if (/^[|>][-+]?$/.test(rest)) return parseBlockScalar(state, indent, rest);
  const value = parseInline(state, rest);
  const next = peek(state);
  if (next !== null && next.indent > indent && !(inMapping === false && isSequenceItem(next.content))) {
    fail(state, "multi-line scalars are not supported; use a block scalar (|)");
  }
  return value;
}

function parseBlockScalar(state, indent, header) {
  const folded = header.startsWith(">");
  const chomp = header.slice(1);
  const body = [];
  let blockIndent = null;
  while (state.index < state.lines.length) {
    const line = state.lines[state.index];
    if (line.trim() === "") {
      body.push("");
      state.index += 1;
      continue;
    }
    const lineIndent = indentOf(line);
    if (lineIndent <= indent) break;
    blockIndent ??= lineIndent;
    if (lineIndent < blockIndent) break;
    body.push(line.slice(blockIndent));
    state.index += 1;
  }
  while (body.length > 0 && body.at(-1) === "") body.pop();
  let text = folded ? body.join(" ").replace(/ {2,}/g, " ") : body.join("\n");
  if (chomp !== "-" && body.length > 0) text += "\n";
  return text;
}

function parseInline(state, text) {
  if (text.startsWith("[")) {
    if (!text.endsWith("]")) fail(state, "flow sequences must close on the same line");
    const inner = text.slice(1, -1).trim();
    if (inner === "") return [];
    return splitFlow(state, inner).map((item) => parseScalar(state, item.trim()));
  }
  if (text.startsWith("{")) {
    if (text === "{}") return {};
    fail(state, "flow mappings are not supported");
  }
  return parseScalar(state, text);
}

function splitFlow(state, text) {
  const items = [];
  let quote = null;
  let start = 0;
  for (let i = 0; i < text.length; i += 1) {
    const c = text[i];
    if (quote) {
      if (c === quote) quote = null;
    } else if (c === "'" || c === '"') quote = c;
    else if (c === "[" || c === "{") fail(state, "nested flow collections are not supported");
    else if (c === ",") {
      items.push(text.slice(start, i));
      start = i + 1;
    }
  }
  items.push(text.slice(start));
  return items;
}

function parseScalar(state, text) {
  if (text.startsWith("'")) {
    if (!text.endsWith("'") || text.length < 2) fail(state, "unterminated single-quoted string");
    return text.slice(1, -1).replace(/''/g, "'");
  }
  if (text.startsWith('"')) {
    if (!text.endsWith('"') || text.length < 2) fail(state, "unterminated double-quoted string");
    return JSON.parse(text);
  }
  if (/^[&*!%@`]/.test(text)) fail(state, `anchors, aliases, tags and reserved indicators are not supported: ${text}`);
  return text;
}
