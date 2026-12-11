/**
 * The Appearance setting. It's saved on the account; this device also remembers the last one, so the page starts in the
 * right colors before the account has loaded (see the script in index.html) and while logged out.
 */
export const LOOKS = [
  { id: "charmed", name: "Charmed", about: "Light, as designed." },
  { id: "dark", name: "Dark", about: "Easier on the eyes at night." },
  { id: "device", name: "Match my device", about: "Light or dark, following your phone or computer's setting." },
] as const;
export type Look = (typeof LOOKS)[number]["id"];

export function applyLook(look: Look) {
  document.documentElement.dataset.look = look;
  try {
    localStorage.setItem("look", look);
  } catch {
    // Storage can be turned off. The account still has it.
  }
}
