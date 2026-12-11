/**
 * Details the legal pages need. While `draft` is true each page says so, and blanks are highlighted.
 * Before launch: form the LLC (or name whoever really runs Charmed), make the contact address receive mail, then set
 * `draft` to false. site.test.ts refuses that while the placeholders are still here.
 */
export const LEGAL = {
  draft: true,
  /** The person or company that runs Charmed, as on official papers. */
  operator: "charmed.lol LLC",
  /** Where members write about privacy, safety and anything else. */
  contact: "support@charmed.lol",
  /** Whose laws apply to the terms. */
  state: "Texas",
  /** How many days database backups are kept before they're overwritten. */
  backupDays: "",
  /** When the pages last changed in a way that matters, such as "January 5, 2027". */
  updated: "",
};
