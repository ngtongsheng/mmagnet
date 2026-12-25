// How long ago a file was written, as a list says it.

/** `age` in seconds before `now`. */
export function ageText(age: number, now = new Date()): string {
  const then = new Date(now.getTime() - age * 1000);
  const daysBefore = (days: number) => new Date(now.getFullYear(), now.getMonth(), now.getDate() - days);
  if (then >= daysBefore(0)) {
    if (age < 60) return "just now";
    const [count, unit] = age < 3600 ? [Math.floor(age / 60), "minute"] : [Math.floor(age / 3600), "hour"];
    return `${count} ${unit}${count === 1 ? "" : "s"} ago`;
  }
  if (then >= daysBefore(1)) return "yesterday";
  const year = then.getFullYear() === now.getFullYear() ? undefined : "numeric";
  return then.toLocaleDateString("en-GB", { day: "numeric", month: "short", year });
}
