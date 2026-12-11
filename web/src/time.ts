/** When a message was sent, as short as it can be: "6:42 PM", "Tuesday", "Dec 3" or "Dec 3, 2025". */
export function whenText(at: string, now = new Date()) {
  const then = new Date(at);
  const days = (startOfDay(now) - startOfDay(then)) / 86_400_000;
  if (days < 1) return then.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" });
  if (days === 1) return "Yesterday";
  if (days < 7) return then.toLocaleDateString("en-US", { weekday: "long" });
  const sameYear = then.getFullYear() === now.getFullYear();
  return then.toLocaleDateString("en-US", { month: "short", day: "numeric", year: sameYear ? undefined : "numeric" });
}

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
