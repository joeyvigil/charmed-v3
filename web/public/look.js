// Starts the page in the colors this device last used, before anything draws. See src/look.ts.
try {
  const look = localStorage.getItem("look");
  if (["charmed", "dark", "device"].includes(look)) document.documentElement.dataset.look = look;
} catch {
  // Storage can be turned off; the account's setting applies once it loads.
}
