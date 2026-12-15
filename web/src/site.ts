/**
 * Details the legal pages need. While `draft` is true each page says so, and blanks are highlighted. site.test.ts
 * refuses `draft: false` while placeholders or blanks remain.
 */
export const LEGAL = {
  draft: false,
  /** Details shown highlighted, as stand-ins. */
  placeholders: [] as string[],
  /** Who runs Charmed. There is no company, and the owner keeps their name off the site (December 2026). */
  operator: "an individual in Texas",
  /** Where members write about privacy, safety and anything else. */
  contact: "support@charmed.lol",
  /** Whose laws apply to the terms. */
  state: "Texas",
  /** How many days database backups are kept before they're overwritten. */
  backupDays: "30",
  /** When the pages last changed in a way that matters, such as "January 5, 2027". */
  updated: "December 15, 2026",
};
