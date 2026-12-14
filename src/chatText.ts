/** Renders Google Chat's message markup as safe HTML. */

const esc = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const SAFE_URL = /^(https?:\/\/|mailto:)/i;

/**
 * Chat markup: *bold*, _italic_, ~strike~, `code`, ```block```, <url|label>, <url>, <users/ID>.
 * All text is escaped first, so nothing in a message can inject HTML; links keep only http(s)/mailto.
 */
export function chatHtml(src: string, mentions: Record<string, string> = {}): string {
  const out: string[] = [];
  // Code blocks first: their content is literal.
  const parts = src.split(/(```[\s\S]*?```)/g);
  for (const part of parts) {
    if (part.startsWith("```") && part.endsWith("```") && part.length >= 6) {
      out.push(`<pre>${esc(part.slice(3, -3).replace(/^\n/, ""))}</pre>`);
      continue;
    }
    out.push(inline(part, mentions));
  }
  return out.join("");
}

function inline(text: string, mentions: Record<string, string>): string {
  // Stash literal pieces (inline code, links, mentions) so emphasis marks inside them are untouched.
  const stash: string[] = [];
  const keep = (html: string) => `\u0000${stash.push(html) - 1}\u0000`;

  let s = text.replace(/`([^`\n]+)`/g, (_, c) => keep(`<code>${esc(c)}</code>`));
  // Bots often send standard Markdown: backslash escapes and [label](url) links.
  s = s.replace(/\\([\\[\]()*_~`#>-])/g, (_, c) => keep(esc(c)));
  s = s.replace(/\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)/g, (_, label: string, url: string) =>
    keep(`<a href="${esc(url)}" data-url="${esc(url)}">${esc(label)}</a>`),
  );
  s = s.replace(/<([^<>|\s]+)(?:\|([^<>]*))?>/g, (all, target: string, label?: string) => {
    if (target.startsWith("users/")) {
      const name = mentions[target];
      return keep(`<span class="mention">@${esc(name ?? (target === "users/all" ? "all" : "ユーザー"))}</span>`);
    }
    if (SAFE_URL.test(target)) {
      return keep(`<a href="${esc(target)}" data-url="${esc(target)}">${esc(label || target)}</a>`);
    }
    return all;
  });
  // Bare URLs.
  s = s.replace(/https?:\/\/[^\s<>]+/g, (u) => {
    const trail = u.match(/[.,!?)\]]+$/)?.[0] ?? "";
    const url = trail ? u.slice(0, -trail.length) : u;
    return keep(`<a href="${esc(url)}" data-url="${esc(url)}">${esc(url)}</a>`) + trail;
  });

  s = esc(s);
  // Markdown-style **bold** (bots write it even with spaces inside).
  s = s.replace(/\*\*(?=\S|\s\S)([^\n]+?)\*\*/g, "<strong>$1</strong>");
  // Emphasis must start and end at a non-space, like Chat.
  s = s
    .replace(/(^|[\s(（、。])\*(?=\S)([^*\n]*?\S)\*(?=$|[\s).,!?、。）])/g, "$1<strong>$2</strong>")
    .replace(/(^|[\s(（、。])_(?=\S)([^_\n]*?\S)_(?=$|[\s).,!?、。）])/g, "$1<em>$2</em>")
    .replace(/(^|[\s(（、。])~(?=\S)([^~\n]*?\S)~(?=$|[\s).,!?、。）])/g, "$1<s>$2</s>");
  return s.replace(/\u0000(\d+)\u0000/g, (_, i) => stash[Number(i)]);
}
