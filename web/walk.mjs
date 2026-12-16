// Walks through the running site in a real browser, the way a new member would, and fails on any crash, error in the
// browser or page that is wider than the screen. Needs `docker compose --profile app up -d --build` and Chromium.
// Set SHOTS to a folder to also save screenshots.
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";

const SITE = process.env.SITE ?? "http://localhost:8100";
const ROOT = fileURLToPath(new URL("..", import.meta.url));
const docker = (...args) => execFileSync("docker", ["compose", "--profile", "app", ...args], { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
const email = `walk-${Date.now()}@example.com`;
const email2 = `walk2-${Date.now()}@example.com`;
const problems = [];

const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/usr/bin/chromium", args: ["--no-sandbox"] });
function watch(p) {
  p.setDefaultTimeout(15_000);
  p.on("pageerror", (e) => problems.push(`crash: ${e}`));
  // The browser also logs every refused request, such as a wrong password. Those are expected.
  p.on("console", (m) => m.type() === "error" && !m.text().startsWith("Failed to load resource") && problems.push(m.text()));
  p.on("response", (r) => r.status() >= 500 && problems.push(`${r.status()} ${r.url()}`));
  return p;
}
const page = watch(await browser.newPage());
// A second person, logged in separately, to send and receive messages.
const other = watch(await (await browser.createBrowserContext()).newPage());
other.on("dialog", (d) => d.accept());
let confirmLeaving = true;
const dialogs = [];
page.on("dialog", (d) => {
  dialogs.push(d.message());
  return confirmLeaving ? d.accept() : d.dismiss();
});

const button = (text, p = page) => p.locator(`::-p-xpath(//*[self::button or self::a][normalize-space()="${text}"])`);
const see = (text, p = page) => p.waitForFunction((t) => document.body.innerText.includes(t), {}, text);
async function fill(label, value, p = page) {
  await p.locator(`::-p-aria(${label})`).fill(value);
}
function link(kind) {
  const links = docker("logs", "--tail", "60", "app").match(new RegExp(`http\\S+/${kind}#\\w+`, "g"));
  if (!links) throw new Error("no email in the app's log: the walkthrough needs RESEND_API_KEY unset in .env");
  return links.at(-1);
}
const confirmLink = () => link("verify");
async function look(name) {
  for (const [size, width, height] of [["wide", 1280, 800], ["phone", 390, 844]]) {
    await page.setViewport({ width, height });
    await page.evaluate(() => new Promise((r) => setTimeout(r, 250)));
    const extra = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    if (extra > 0) problems.push(`${name} is ${extra}px too wide on a ${size} screen`);
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}-${size}.png`, fullPage: true });
  }
  await page.setViewport({ width: 1280, height: 800 });
}
/** The page's background color, as "rgb(r, g, b)". */
const background = () => page.evaluate(() => getComputedStyle(document.body.parentElement).backgroundColor);
async function step(name, action) {
  process.stdout.write(`${name}… `);
  await action();
  console.log("ok");
}

try {
  await step("read the policies", async () => {
    for (const [path, title] of [["/terms", "Terms of use"], ["/privacy", "Privacy policy"], ["/safety", "Safety"]]) {
      await page.goto(`${SITE}${path}`);
      await see(title);
      await look(path.slice(1));
    }
    await page.locator("footer a[href=\"/terms\"]").click();
    await see("Who can join");
  });
  await step("sign up", async () => {
    await page.goto(SITE);
    await fill("First name", "Walker");
    await look("signup");
    await fill("Email", email);
    await fill("Password (8 characters or more)", "correct horse");
    await fill("Birthday", "1998-04-12");
    await button("Create account").click();
    await see("Check your email");
  });
  await step("confirm the email", async () => {
    await page.goto(confirmLink());
    await see("let's set up your profile");
  });
  await step("add photos", async () => {
    const files = ["alex.jpg", "alex-hike.jpg"].map((f) => `${ROOT}dev/photos/${f}`);
    await (await page.waitForSelector(".slot input")).uploadFile(...files);
    await page.waitForFunction(() => document.querySelectorAll(".photos img").length === 2 && !document.querySelector("[aria-busy=true]"));
    const first = () => page.$eval(".photos img", (i) => i.src);
    const before = await first();
    await page.locator("::-p-aria(Make photo 2 your main photo)").click();
    await page.waitForFunction((src) => document.querySelector(".photos img").src !== src, {}, before);
  });
  await step("the required parts are asked for", async () => {
    await button("Save and see people").click();
    await see("Add your city");
    await fill("City", "Nowhereville");
    await button("Dating").click();
    await button("Save and see people").click();
    await see("don't know that city");
    await button("Dating").click();
  });
  await step("fill in the profile", async () => {
    await fill("City", "chica");
    await button("Chicago, IL").click();
    await button("Women").click();
    await page.locator("textarea").fill("Map maker at work, map completionist at home.");
    await button("Dating").click();
    for (const game of ["Hades", "Catan"]) await button(game).click();
    await fill("Find a game to add", "My Own Game");
    await button("Add “My Own Game”").click();
    await button("Books").click();
    await button("Piranesi").click();
    await button("Hobbies").click();
    await button("Hiking").click();
    await button("Sports").click();
    await button("Tennis").click();
    await button("Nord").click();
    await look("edit");
    await button("Preview").click();
    await see("How others will see you");
    await button("Keep editing").click();
  });
  await step("leaving asks about unsaved changes", async () => {
    confirmLeaving = false;
    await button("People").click();
    for (let i = 0; i < 20 && !dialogs.length; i++) await new Promise((r) => setTimeout(r, 100));
    if (!dialogs.some((d) => d.includes("without saving"))) throw new Error(`no warning was shown, now at ${page.url()}`);
    await see("let's set up your profile");
    confirmLeaving = true;
  });
  await step("save", async () => {
    await button("Save and see people").click();
    await page.waitForFunction(() => location.pathname === "/");
    await see("Rosa");
    await look("people");
    await button("Profile").click();
    await see("My Own Game");
    await look("me");
  });
  await step("view someone", async () => {
    await page.goto(SITE);
    await page.locator("select").fill("any");
    await see("people");
    // Theo is the only sample person who does this, and is in Indianapolis.
    await page.locator("input[type=search]").fill("running");
    await see("1 person");
    await page.locator(".people li a").click();
    await see("miles away");
    await look("person");
    await button("Back to people").click();
    await see("1 person");
    if ((await page.$eval("input[type=search]", (i) => i.value)) !== "running") throw new Error("the search was forgotten");
  });
  await step("filter people", async () => {
    await page.locator(".bar label:nth-child(2) select").fill("25");
    await see("Nobody matches all of that yet");
    await look("nobody");
    await button("Clear filters").click();
    await see("Theo");
    await button("Catan").click();
    await page.waitForFunction(() => !document.querySelector(".results[aria-busy=true]") && !document.querySelector(".results").innerText.includes("Theo"));
    await page.setViewport({ width: 390, height: 844 });
    await button("Filters (1)").click();
    await look("filters");
  });
  await step("someone writes", async () => {
    await other.goto(SITE);
    await fill("First name", "Bea", other);
    await fill("Email", email2, other);
    await fill("Password (8 characters or more)", "correct horse", other);
    await fill("Birthday", "1996-02-03", other);
    await button("Create account", other).click();
    await see("Check your email", other);
    await other.goto(confirmLink());
    await fill("City", "plano", other);
    await button("Plano, TX", other).click();
    await button("Friends", other).click();
    await button("Save and see people", other).click();
    await other.waitForFunction(() => location.pathname === "/");
    await other.goto(`${SITE}/?show=any&q=Walker`);
    await other.locator(".people li a").click();
    await button("Message Walker", other).click();
    await see("Say hi to Walker", other);
    await fill("Write a message", "Hi Walker! Catan sometime?", other);
    await button("Send", other).click();
    await see("goes to Walker's Requests", other);
  });
  await step("it arrives without reloading", async () => {
    await page.goto(SITE);
    await page.waitForFunction(() => document.querySelector(".badge")?.textContent.includes("1"));
    await button("Messages, 1 unread").click();
    await button("Requests (1)").click();
    await page.locator(".convo").click();
    await see("Catan sometime?");
    await see("Reply to start chatting with Bea");
    await look("request");
    await fill("Write a message", "Sure! Friday?");
    await button("Send").click();
    await see("Sure! Friday?", other);
    await fill("Write a message", "Friday works", other);
    await button("Send", other).click();
    await see("Friday works");
    // A message you're looking at doesn't count as unread.
    await page.waitForFunction(() => !document.querySelector(".badge"), { timeout: 3000 });
    await page.waitForFunction(() => !document.querySelector(".convo.unread"));
    await look("messages");
  });
  await step("report and block", async () => {
    await button("View profile").click();
    await button("Report or block").click();
    await button("Fake profile").click();
    await see("Thanks for telling us");
    await look("report");
    await button("Block Bea").click();
    await see("You blocked Bea.");
    await other.waitForFunction(() => !document.querySelector(".thread .log"));
    await other.goto(`${SITE}/messages`);
    await see("Nothing here yet", other);
  });
  await step("review the report as an admin", async () => {
    docker("exec", "-T", "db", "psql", "-qU", "charmed", "charmed_dev", "-c", `update users set is_admin = true where email = '${email}'`);
    await page.goto(`${SITE}/me`);
    await button("Admin").click();
    await see("Bea, 30");
    await see("Fake profile");
    await look("admin");
    await page.locator("::-p-aria(Note)").fill("Walkthrough test");
    await button("Suspend Bea").click();
    await see("No reports to review.");
    await see("Welcome back", other);
    await button("Suspended").click();
    await see("Walkthrough test");
    await button("Undo").click();
    await see("Nobody is suspended.");
  });
  await step("change the appearance", async () => {
    await button("Profile").click();
    await button("Account").click();
    await see(email);
    await look("account");
    if ((await background()) !== "rgb(255, 255, 255)") throw new Error("the site doesn't start light");
    await page.locator("::-p-text(Dark)").click();
    await page.waitForFunction(() => getComputedStyle(document.documentElement).backgroundColor === "rgb(27, 18, 32)");
    await look("account-dark");
    await page.locator("::-p-text(Match my device)").click();
    await page.emulateMediaFeatures([{ name: "prefers-color-scheme", value: "light" }]);
    if ((await background()) !== "rgb(255, 255, 255)") throw new Error("Match my device isn't light on a light device");
    await page.emulateMediaFeatures([{ name: "prefers-color-scheme", value: "dark" }]);
    if ((await background()) !== "rgb(27, 18, 32)") throw new Error("Match my device isn't dark on a dark device");
    await page.emulateMediaFeatures([]);
    await page.locator("::-p-text(Dark)").click();
    await page.reload();
    await see(email);
    if ((await background()) !== "rgb(27, 18, 32)") throw new Error("Dark doesn't last after reloading");
    for (const [path, name] of [["/", "people-dark"], ["/messages", "messages-dark"], ["/me", "profile-dark"], ["/me/edit", "edit-dark"], ["/safety", "safety-dark"]]) {
      await page.goto(`${SITE}${path}`);
      await page.waitForSelector("main h1, main h2");
      await look(name);
    }
  });
  await step("turn off message emails", async () => {
    await page.goto(`${SITE}/account`);
    const box = "::-p-aria(Email me when someone writes and I'm not on Charmed)";
    if (!(await page.$eval(box, (b) => b.checked))) throw new Error("message emails don't start on");
    // Waits for the save itself: waiting for the network to go quiet sometimes never ended, with every response in.
    const saved = page.waitForResponse((r) => r.url().endsWith("/api/me/message-emails") && r.ok());
    await page.locator(box).click();
    await saved;
    await page.reload();
    await see(email);
    if (await page.$eval(box, (b) => b.checked)) throw new Error("turning message emails off didn't last");
  });
  await step("log out and back in", async () => {
    await button("Profile").click();
    await button("Log out").click();
    await look("login-dark");
    // Forget it on this device: logging back in should bring it back from the account.
    await page.evaluate(() => localStorage.clear());
    await page.reload();
    await see("Welcome back");
    if ((await background()) !== "rgb(255, 255, 255)") throw new Error("a new device doesn't start light");
    await see("Welcome back");
    await fill("Email", email);
    await fill("Password", "wrong password");
    await page.locator("form .primary").click();
    await see("don't match");
    await fill("Password", "correct horse");
    await page.locator("form .primary").click();
    await page.waitForSelector(".people");
    await page.waitForFunction(() => getComputedStyle(document.documentElement).backgroundColor === "rgb(27, 18, 32)");
  });
  await step("forgot password", async () => {
    await button("Profile").click();
    await button("Log out").click();
    await button("Forgot your password?").click();
    await fill("Email", email);
    await button("Send the link").click();
    await see("we sent it a link");
    await page.goto(link("reset"));
    await fill("New password (8 characters or more)", "a new password");
    await button("Save and log in").click();
    await page.waitForSelector(".people");
  });
  await step("delete the account", async () => {
    await page.goto(`${SITE}/account`);
    await fill("Your password", "wrong password");
    await button("Delete my account").click();
    await see("isn't your current password");
    await fill("Your password", "a new password");
    await button("Delete my account").click();
    await see("Your account is deleted");
    await page.goto(`${SITE}/login`);
    await fill("Email", email);
    await fill("Password", "a new password");
    await page.locator("form .primary").click();
    await see("don't match");
  });
} catch (e) {
  console.log("failed");
  problems.push(String(e));
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/failed.png` });
} finally {
  await browser.close();
  // Their photo files are removed by the API's cleanup within ten minutes.
  docker("exec", "-T", "db", "psql", "-qU", "charmed", "charmed_dev", "-c", `delete from users where email in ('${email}', '${email2}')`);
}
for (const p of problems) console.error(p);
console.log(problems.length ? "\nSomething is wrong." : "\nEverything works.");
process.exit(problems.length ? 1 : 0);
