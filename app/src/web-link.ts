/**
 * The web link in a text, ready to show, or undefined if it is none. It only picks what the dialogs say and show: the
 * Rust side decides what is asked for.
 */
export function webLink(text: string): string | undefined {
  const link = text
    .trim()
    .replace(/^"+|"+$/g, "")
    .trim();
  const address = /^https:\/\/([^?#]+)/i.exec(link)?.[1];
  if (!address || address.startsWith("/") || /[\s\p{Cc}]/u.test(link)) return undefined;
  const slash = address.indexOf("/");
  if (slash >= 0 && address.slice(slash).toLowerCase().endsWith(".torrent")) return undefined;
  // Such as marks that turn the reading direction round.
  return link.replace(/\p{Cf}/gu, "");
}
