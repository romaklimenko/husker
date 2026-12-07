// Pure functions of the phone page. They touch no document and no network,
// so `node --test web/logic.test.mjs` can run them.

/** The local calendar date as YYYY-MM-DD. The server groups tasks by this date. */
export function localDate(date = new Date()) {
  const pad = (number) => String(number).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/**
 * Reads a pairing code from typed text, from an address, or from the part after `#`.
 * Returns the 12 characters, or null when the text holds no code.
 */
export function readCode(text) {
  if (typeof text !== "string") return null;
  const marker = text.lastIndexOf("code=");
  const raw = marker >= 0 ? text.slice(marker + 5).split(/[&#]/)[0] : text;
  const code = raw
    .toUpperCase()
    .replace(/[\s-]/g, "")
    .replace(/O/g, "0")
    .replace(/[IL]/g, "1");
  return /^[0-9A-HJKMNP-TV-Z]{12}$/.test(code) ? code : null;
}

/** Danish for a Danish browser, English otherwise. A saved choice wins. */
export function pickLanguage(saved, browser) {
  if (saved === "da" || saved === "en") return saved;
  return typeof browser === "string" && browser.toLowerCase().startsWith("da") ? "da" : "en";
}

/** The groups of a view for one list: other rows hidden, empty groups dropped, counts renewed. */
export function filterGroups(groups, listId) {
  if (!listId) return groups;
  return groups
    .map((group) => {
      const rows = group.rows.filter((row) => row.list_id === listId);
      return { ...group, rows, count: rows.length };
    })
    .filter((group) => group.rows.length > 0);
}

/** The row with this id, or null. */
export function findRow(view, id) {
  for (const group of view?.groups ?? []) {
    const row = group.rows.find((candidate) => candidate.id === id);
    if (row) return row;
  }
  return null;
}

/** A copy of the view in which one row has other values. The row keeps its place. */
export function patchRow(view, id, patch) {
  return {
    ...view,
    groups: view.groups.map((group) => ({
      ...group,
      rows: group.rows.map((row) => (row.id === id ? { ...row, ...patch } : row)),
    })),
  };
}

/**
 * A copy of the All tasks view whose lists count their open rows again. All tasks holds
 * every open task, so the count of a list is the number of its open rows.
 */
export function recount(view) {
  const open = new Map();
  for (const group of view.groups) {
    for (const row of group.rows) {
      if (row.status === "open") open.set(row.list_id, (open.get(row.list_id) ?? 0) + 1);
    }
  }
  return { ...view, lists: view.lists.map((list) => ({ ...list, count: open.get(list.id) ?? 0 })) };
}

/**
 * Appends the next page of a view. A group that continues across pages stays one group.
 * Its count is the server's: the number of rows of the whole group, loaded or not.
 */
export function appendPage(view, page) {
  const groups = view.groups.map((group) => ({ ...group, rows: [...group.rows] }));
  for (const group of page.groups) {
    const last = groups[groups.length - 1];
    if (last && last.key === group.key) {
      last.rows.push(...group.rows);
      last.count = group.count;
    } else {
      groups.push({ ...group, rows: [...group.rows] });
    }
  }
  return { ...page, groups };
}

/** The number of rows a view holds on the phone. */
export function rowCount(view) {
  return (view?.groups ?? []).reduce((count, group) => count + group.rows.length, 0);
}

/** A kept view that this page can draw, or null. A release can change the shape of a view. */
export function drawable(view) {
  const ok =
    Array.isArray(view?.lists) &&
    Array.isArray(view?.groups) &&
    view.groups.every((group) => Array.isArray(group?.rows) && group.rows.every((row) => typeof row?.id === "string"));
  return ok ? view : null;
}

/** A new task identifier: 32 lowercase hexadecimal characters from 16 random bytes. */
export function newId(random = (bytes) => crypto.getRandomValues(bytes)) {
  const bytes = random(new Uint8Array(16));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

// The scheme of a web address in any ASCII letter case. Without the `u` flag,
// `i` does not match `ſ` (U+017F) as `s`, as the terminal's rule does not.
const SCHEME = /https?:\/\//iy;
// A web address ends before whitespace, a control character, `<`, `>`, `"`, or a backtick.
const ADDRESS_END = /[\p{White_Space}\p{Cc}<>"`]/u;
// A scheme right after a letter or a number is part of a word.
const WORD = /^[\p{Alphabetic}\p{N}]$/u;
// A closing bracket and its opening one.
const BRACKETS = new Map([
  [")", "("],
  ["]", "["],
  ["}", "{"],
]);

/** Removes trailing punctuation and closing brackets without an opening match. */
function trimAddress(address) {
  const counts = new Map();
  for (const [close, open] of BRACKETS) {
    let opens = 0;
    let closes = 0;
    for (const character of address) {
      if (character === open) opens += 1;
      else if (character === close) closes += 1;
    }
    counts.set(close, { opens, closes });
  }
  let end = address.length;
  while (end > 0) {
    const last = address[end - 1];
    const count = counts.get(last);
    let remove;
    if (count) {
      remove = count.closes > count.opens;
      if (remove) count.closes -= 1;
    } else {
      remove = ".,:;!?'*".includes(last);
    }
    if (!remove) break;
    end -= 1;
  }
  return address.slice(0, end);
}

/**
 * The web addresses of a text, in order, as `{ start, end, address }` with
 * string indices. The rule is the terminal's (`find_links` in `src/links.rs`):
 * an address starts with the scheme http or https and `://`, at the start of the text or
 * after a character that is not a letter or a number. It ends before
 * whitespace, a control character, `<`, `>`, `"`, or a backtick. Trailing
 * punctuation and unmatched closing brackets are left out, and something must
 * follow `://`.
 */
export function findLinks(text) {
  const links = [];
  if (typeof text !== "string") return links;
  let previous = "";
  let skipTo = 0;
  let start = 0;
  for (const character of text) {
    const here = start;
    start += character.length;
    const afterWord = WORD.test(previous);
    previous = character;
    if (here < skipTo || afterWord) continue;
    SCHEME.lastIndex = here;
    const scheme = SCHEME.exec(text);
    if (!scheme) continue;
    const rest = text.slice(here);
    const length = rest.search(ADDRESS_END);
    const address = trimAddress(length < 0 ? rest : rest.slice(0, length));
    if (address.length > scheme[0].length) {
      links.push({ start: here, end: here + address.length, address });
      skipTo = here + address.length;
    }
  }
  return links;
}

/** A text as parts in order: `{ text }` for plain text and `{ text, address }` for a web address. */
export function linkParts(text) {
  const parts = [];
  let at = 0;
  for (const link of findLinks(text)) {
    if (link.start > at) parts.push({ text: text.slice(at, link.start) });
    parts.push({ text: link.address, address: link.address });
    at = link.end;
  }
  if (typeof text === "string" && at < text.length) parts.push({ text: text.slice(at) });
  return parts;
}
